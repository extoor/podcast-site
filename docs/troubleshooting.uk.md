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
  `templates/checks.yaml`; у тексті помилки є готова команда для виправлення (див. rclone нижче).
- Перевірити, що чарт рендериться з вашими значеннями, не чіпаючи кластер:

```sh
helm template podcast-site deploy/helm/podcast-site -f deploy/local/values.yaml | less
```

## Збирання сайту (generator)

Веб і Gopher готові, лише коли генератор хоча б раз зібрав сайт.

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
2026-12-07 21:15:19 UTC  ✗  Audius: тренды: таймаут
```

У кінці журналу — рядок `Готово: … страниц HTML …`. Версію зібраного сайту видно внизу
сторінки (`rev <коміт>`) і в кореневому меню Gopher (`Версия:`): якщо там старий коміт — образ
не оновився (`rollout restart` і перезбирання, див. «Оновлення» в [deploy.uk.md](deploy.uk.md)).

Завершений Job генератора видаляється через `generator.ttlSecondsAfterFinished` (типово
доба): журнал невдалого запуску треба встигнути подивитися за цей час.

## rclone (аудіо)

**1. Ключ Secret.** Драйвер читає лише `configData`:

```sh
kubectl -n podcasts get secret podcast-site-rclone -o go-template='{{range $k,$v := .data}}{{$k}}{{"\n"}}{{end}}'
```

Має бути рівно `configData`. Якщо там `rclone.conf` — перестворити:

```sh
kubectl -n podcasts delete secret podcast-site-rclone
kubectl -n podcasts create secret generic podcast-site-rclone --from-file=configData=rclone.conf
kubectl -n podcasts delete pod -l app.kubernetes.io/instance=podcast-site
```

**2. Секції конфігурації** (без ключів — лише імена й типи):

```sh
kubectl -n podcasts get secret podcast-site-rclone -o jsonpath='{.data.configData}' | base64 -d | grep -E '^\[|^type|^remote'
```

Потрібні секція `[crypt]` з `remote = <s3-remote>:<bucket>` і сама секція S3-remote. Якщо
конфігурацію зашифровано паролем, вивантажте відкриту копію: `rclone config show crypt` і
`rclone config show <s3-remote>`.

**3. Журнал драйвера на ноді пода** — тут видно помилки монтування й розшифрування:

```sh
NODE=$(kubectl -n podcasts get pod -l app.kubernetes.io/component=web -o jsonpath='{.items[0].spec.nodeName}')
POD=$(kubectl get pods -A -l app=csi-rclone-node --field-selector spec.nodeName=$NODE -o jsonpath='{.items[0].metadata.namespace} {.items[0].metadata.name}')
kubectl -n ${POD% *} logs ${POD#* } -c rclone --since 15m | grep -iE 'error|fail|crypt|NodePublish' | tail -40
```

**4. Той самий конфіг вручну** — разовий под із rclone, щоб побачити, що лежить за шляхом
(`remotePath` у values має збігатися, з точністю до регістру й літери `s`):

```sh
kubectl -n podcasts apply -f - <<'EOF'
apiVersion: v1
kind: Pod
metadata: { name: rclone-cli }
spec:
  restartPolicy: Never
  securityContext:
    runAsNonRoot: true
    runAsUser: 65532
    seccompProfile: { type: RuntimeDefault }
  containers:
    - name: rclone
      image: rclone/rclone:latest
      command: [sleep, "3600"]
      env:
        - { name: RCLONE_CONFIG, value: /cfg/rclone.conf }
        - { name: HOME, value: /tmp }
      securityContext:
        allowPrivilegeEscalation: false
        capabilities: { drop: [ALL] }
      volumeMounts:
        - { name: cfg, mountPath: /cfg/rclone.conf, subPath: configData, readOnly: true }
  volumes:
    - name: cfg
      secret: { secretName: podcast-site-rclone }
EOF
kubectl -n podcasts wait --for=condition=Ready pod/rclone-cli
kubectl -n podcasts exec rclone-cli -- rclone lsd <remote>:
kubectl -n podcasts exec rclone-cli -- rclone lsd <remote>:<dir>
kubectl -n podcasts exec rclone-cli -- rclone lsf <remote>:<dir>/<podcasts>
kubectl -n podcasts delete pod rclone-cli --now
```

Порожньо в `<remote>:`, хоча в бакеті є дані, — неправильні паролі crypt або `remote` вказує
не туди. Помилка доступу — проблема в S3-секції.

**5. Типові симптоми:**

| Ознака | Що робити |
|---|---|
| `FailedMount … either configData or remoteType must be provided` | Ключ Secret не `configData` — крок 1. |
| `/media` порожній | Неправильний `media.csi.volumeAttributes.remotePath` або ключі crypt — кроки 2 і 4. |
| `/media`: `Permission denied` | Том без `allow-other`/`uid`/`gid` (чарт додає їх сам) — перевірте `podSecurityContext` і `media.csi.mountOptions`. |
| PVC `Pending`, `volume … already bound to a different claim` | PV залишився `Released` після видалення PVC: `kubectl patch pv <pv> --type json -p '[{"op":"remove","path":"/spec/claimRef/uid"}]'` |

Зміни Secret підхоплюються лише під час нового монтування — після зміни видаліть поди.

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
