[English](troubleshooting.md) | **Українська** | [Русский](troubleshooting.ru.md)

# Якщо не працює: що перевірити

Шпаргалка з перевірок, які знадобилися під час першого деплою. Команди розраховані на реліз
`podcast-site` у неймспейсі `podcasts`; змініть, якщо у вас інакше. Коментарів усередині
команд немає: у zsh без `interactive_comments` `#` ламає рядок.

Починати завжди із загальної картини:

```sh
kubectl -n podcasts get pods,pvc,certificate,ingressroute
kubectl -n podcasts get events --sort-by=.lastTimestamp | tail -20
```

Под у `ContainerCreating` або `Pending` — дивіться `describe`, там причина (том, мережа,
планувальник):

```sh
kubectl -n podcasts describe pod -l app.kubernetes.io/component=gopherd | tail -20
```

## Helm

- `helm upgrade --install` падає з повідомленням про Secret або `configData` — це перевірка
  `templates/checks.yaml`; у тексті помилки є готова команда для виправлення (див. «Медіатеки в S3» нижче).
- Перевірити, що чарт рендериться з вашими значеннями, не чіпаючи кластер:

```sh
helm template podcast-site deploy/helm/podcast-site -f deploy/local/values.yaml | less
```

## Збирання сайту

Веб і Gopher готові, лише коли сайт хоча б раз зібрано. З `app.enabled` його збирає
застосунок — коли стартує і кожні `app.rescanHours` годин:

```sh
kubectl -n podcasts logs deploy/podcast-site-app | tail -40
```

Без нього — генератор:

```sh
kubectl -n podcasts logs job/podcast-site-generator-init
kubectl -n podcasts get cronjob,job
kubectl -n podcasts create job --from=cronjob/podcast-site-generator podcast-site-build-now
kubectl -n podcasts logs -f job/podcast-site-build-now
```

Кожен рядок генератора, застосунку й gopherd — час в UTC, знак і повідомлення (російською):
`·` — новина, `!` — попередження (збирання триває), `✗` — помилка. Кольоровий; `NO_COLOR=1` у змінних
оточення контейнера вимикає кольори.

```text
2026-12-07 21:15:03 UTC  ·  скан media: /media
2026-12-07 21:15:04 UTC  !  media/KissFM: пропущено не-аудио: 1
2026-12-07 21:15:19 UTC  !  Audius: Rock: ответ 429; остаётся прошлая, ей 6 ч
2026-12-07 21:15:20 UTC  ✗  радио: radiod /stations: ответ 503
```

У кінці журналу — рядок `Готово … страниц HTML …`. Версію зібраного сайту видно внизу
сторінки (`rev <коміт>`) і в кореневому меню Gopher (`Версия:`): якщо там старий коміт — образ
не оновився (`rollout restart` і перезбирання, див. «Оновлення» в [deploy.uk.md](deploy.uk.md)).

Завершений Job генератора видаляється через `generator.ttlSecondsAfterFinished` (типово
доба): журнал невдалого запуску треба встигнути подивитися за цей час.

## Медіатеки в S3

У журналі застосунку видно, звідки читається кожна медіатека (remote, сервер, бакет, чи зашифрована;
ключів там немає), і чому якась не читається:

```sh
kubectl -n podcasts logs deploy/podcast-site-app | grep -E 'S3|скан|медиатека'
```

| У журналі | Що робити |
|---|---|
| `rclone.conf: нет remote "…"` | `at` називає remote, якого немає в жодному Secret'і зі `storage.secrets`. |
| `remote …: … не поддерживается` | Налаштування crypt, якого сайт не читає: крок 2 у [deploy.uk.md](deploy.uk.md). |
| `S3 не отвечает: …` | Сервер недоступний із пода: `storage.public`, `storage.inCluster` (неймспейс, мітки, порт), endpoint. |
| `S3: список папки: 403 …` | Ключу не можна дивитися цей префікс: політика в кроці 2 [deploy.uk.md](deploy.uk.md). `SignatureDoesNotMatch` — секретний ключ або регіон. |
| `пропущено чужое имя` | Ім'я не з цього crypt: інший пароль або файл, покладений повз rclone. |
| `блок не расшифрован` | Файл пошкоджено або записано з іншим паролем. |
| `файлов нет, а в прошлый раз было …` | Шлях в `at` неправильний (на теку, якої немає, S3 відповідає порожнім списком): лишається попередня збірка. |

Ключ Secret'а має бути рівно `configData` (лише імена, без значень):

```sh
kubectl -n podcasts get secret podcast-site-rclone -o go-template='{{range $k,$v := .data}}{{$k}}{{"\n"}}{{end}}'
kubectl -n podcasts get secret podcast-site-rclone -o jsonpath='{.data.configData}' | base64 -d | grep -E '^\[|^type|^remote'
```

Змінений Secret читається лише під час запуску: `kubectl -n podcasts rollout restart deploy/podcast-site-app`.

## База

Закриті розділи, вхід або адмінка відповідають 503, а відкриті розділи працюють: застосунок не дістається до свого
PostgreSQL. Причина — в журналі:

```sh
kubectl -n podcasts logs deploy/podcast-site-app | grep -E 'база|База'
```

| У журналі | Що робити |
|---|---|
| `Connection refused`, `не ответила вовремя` | Сервер не працює або недосяжний з пода: його поди, `app.database.podLabels` і `port`, політика з його боку. Один такий рядок одразу після старту, а далі `База готова` — це нормально: мережева політика доходить до нового пода трохи пізніше. |
| `invalid peer certificate` | `caSecret` — не центр цього сервера, або в адресі ім'я, якого немає в сертифікаті. |
| `password authentication failed` | Пароль в `urlSecret` уже не той; після зміни перезапустіть застосунок. |
| `база новее программы` | Старіший образ на новішій базі: поверніть новіший образ. |
| `перенос базы SQLite …` | Старий файл не перенісся, нічого не змінено; рядок називає таблицю або версію. |

## Веб (HTTPS)

```sh
kubectl -n podcasts describe certificate
kubectl -n podcasts get challenge
curl -sI https://<домен>/
curl -sI -r 0-99 https://<домен>/media/<файл>.mp3
curl -sI https://<домен>/playlists/all.m3u8
kubectl -n podcasts logs deploy/podcast-site-web | tail -5
kubectl -n podcasts exec deploy/podcast-site-web -- wget -qO- http://127.0.0.1:8081/health
```

Остання — перевірка готовності: `ok`, коли сайт зібрано, до того — помилка (503). Порт 8081
внутрішній, його немає в Service.

- Сертифікат не випускається — майже завжди DNS або порт 80 не доходить до Traefik (HTTP-01).
- На Range-запит має прийти `206 Partial Content` (інакше в плеєрах не працює перемотування),
  у плейлиста — `Content-Disposition: attachment`.
- Перше поле рядка журналу вебсервера (nginx) — адреса відвідувача. Якщо там адреса Traefik або маршрутизатора:
  поди Traefik не входять у `web.trustedProxies`, або Traefik сам не бачить адресу
  (`externalTrafficPolicy: Local`, без SNAT перед ним).
- Файл грає всюди (у вікні інкогніто, в іншому браузері, на беті), крім одного браузера, а в
  журналі помилок щодо нього немає: цей браузер зберігає стару помилку на цей файл. Помилки віддаються з
  `Cache-Control: no-store` (`nginx/errors.conf`), але отримана до цього могла
  залишитися на строк самого файлу (аудіо — доба, `/player/` і `/fonts/` — рік). Допомагає
  DevTools → Network → «Disable cache» і перезавантаження або очищення даних сайту.

## SoundFont'и (MIDI) і NetworkPolicy

```sh
kubectl -n podcasts get job,pod -l app.kubernetes.io/component=soundfonts
kubectl -n podcasts logs job/podcast-site-soundfonts
kubectl -n podcasts get networkpolicy
curl -sI -r 0-11 https://<domain>/soundfonts/GeneralUser-GS.sf2
```

Job запускається після кожного встановлення/оновлення й видаляється, коли завершився успішно;
у журналі — про кожен файл: на місці, завантажено чи помилка. Файл, сума якого не збігається,
на місце не кладеться (лишається старий).

- Job падає з «не удалось загрузить»: немає DNS або виходу назовні. Йому дозволено DNS до
  подів `networkPolicy.dns` (простір імен і мітки: порівняйте з
  `kubectl -n kube-system get pods --show-labels | grep dns`) і HTTPS на публічні адреси.
  Щоб перевірити, чи винна політика, виконайте оновлення один раз із
  `--set networkPolicy.enabled=false`.
- Сума не збігається: файл за URL змінився (новий реліз); оновіть `sha256` у
  `soundfonts.list`.
- Веб-под недоступний після ввімкнення NetworkPolicy: Traefik не в
  `networkPolicy.traefikNamespace` (простір імен шукається за міткою
  `kubernetes.io/metadata.name`).
- `/soundfonts/…` відповідає 404 на файл зі списку: Job ще не завершився або впав.

## MilkDrop (пресети й текстури плагіна)

```sh
kubectl -n podcasts get job,pod -l app.kubernetes.io/component=milkdrop
kubectl -n podcasts logs job/podcast-site-milkdrop
curl -sI https://<domain>/milkdrop/textures/index.json
```

Job працює як Job SoundFont'ів (вище), лише з архівами: кожен розпаковується в теку з його
назвою, архів із несправжньою сумою не розпаковується ніколи (стара тека лишається).

- Job падає з «не удалось загрузить», а релізу `milkdrop-<n>` із `milkdrop.archives` немає
  (GitHub → Releases): зробіть push тегу (workflow `milkdrop assets` його опублікує), потім
  синхронізуйте знову. Workflow упав на сумах: зібрані архіви відрізняються від
  `milkdrop.archives`; у його лозі — обидві.
- Плагін нічого не показує, у консолі браузера 404 на `/milkdrop/…`: Job ще не завершився
  або впав; `MILKDROP_WASM` у генератора (чи app) є лише з `milkdrop.enabled`.

## Gopher

**1. Сервер живий** (та сама перевірка, що в проб; працює лише зсередини пода, з будь-якої
іншої адреси `/health` — неіснуючий шлях):

```sh
kubectl -n podcasts exec deploy/podcast-site-gopherd -- /usr/local/bin/gopherd --check 127.0.0.1:70
kubectl -n podcasts logs -f deploy/podcast-site-gopherd
```

**2. Ззовні** (з машини поза кластером). Якщо не відповідає, але крок 1 у порядку — справа в мережі.

```sh
curl -v --max-time 10 gopher://<домен>/1/
```

Ще варіант — через вебшлюз: `https://gopher.floodgap.com/gopher/gw?a=gopher%3A%2F%2F<домен>%2F`.

**3. Другий інтерфейс пода.** Multus пише підсумок в анотацію — має бути інтерфейс `net1`
з вашою адресою:

```sh
kubectl -n podcasts get pod -l app.kubernetes.io/component=gopherd -o jsonpath='{.items[0].metadata.annotations.k8s\.v1\.cni\.cncf\.io/network-status}'
kubectl -n podcasts get network-attachment-definitions -o yaml
```

**4. Маршрути й пакети.** Образ distroless — без шелу, тому дивимося налагоджувальним контейнером:

```sh
POD=$(kubectl -n podcasts get pod -l app.kubernetes.io/component=gopherd -o name | head -1)
kubectl -n podcasts debug -it $POD --image=nicolaka/netshoot --profile=netadmin -- bash
```

Усередині:

```sh
ip addr
ip route
ss -ltn
tcpdump -ni net1 tcp port 70
```

- `ip route`: мають бути `0.0.0.0/1` і `128.0.0.0/1` через шлюз із `gopher.network.gateway` на `dev net1`. Якщо є
  лише `default via … dev eth0` — відповіді йдуть у мережу кластера й з'єднання не
  встановлюється: перевірте `gopher.network.gateway`.
- `tcpdump` під час `curl` ззовні: немає вхідних SYN — переадресація порту 70 на маршрутизаторі
  або файрвол; SYN є, а SYN-ACK іде не туди — маршрути (вище).
- `ss -ltn`: gopherd слухає `0.0.0.0:70`.
- Hairpin NAT: перевірка за публічним іменем зсередини тієї самої мережі може не працювати, навіть коли
  ззовні все гаразд, — перевіряйте із зовнішньої машини або через шлюз floodgap.

## Локально (dev-контейнер)

```sh
curl -s gopher://localhost:7070/1/ | head
curl -sI -r 0-99 http://localhost:8080/media/<файл>.mp3
# конфіг nginx так, як його пише образ web-nginx
docker run --rm -e PAGES=app -v "$PWD/nginx:/etc/nginx/site:ro" nginx:alpine sh /etc/nginx/site/entrypoint.sh -t
```

Сторінки й меню беруться з `build/`: після змін коду — знову `cargo run -p sitegen -- --gopher-host <хост>`.
