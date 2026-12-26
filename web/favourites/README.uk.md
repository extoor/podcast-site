[English](README.md) | **Українська** | [Русский](README.ru.md)

# favourites

Сторінка обраного користувача, що ввійшов (`/favourites/`): теки й треки, позначені зірочкою, грає плеєр сайту.
TypeScript і [Svelte](https://svelte.dev); один звичайний скрипт, `window.Favourites`, без запитів будь-куди, крім
сайту.

```sh
npm ci            # те, що названо в package-lock.json; скрипти пакетів не запускаються (.npmrc)
npm run check     # типи
npm run build     # dist/favourites.js
```

`Favourites.attach(options)`: `root` — елемент, який він заповнює, `text` — тексти сторінки (`FavouritesText` у sitegen),
`player` — опції `TextPlayer.attach`, `use` і `made` — наявний плеєр і створений тут, як у
[localfiles](../localfiles/README.uk.md). Запускає його скрипт сайту з опціями з блоку даних сторінки.

Дані дає застосунок (`GET /auth/favourites/list`, `siteapp/src/favourites.rs`), рядки ті самі, що в списках сайту
(`Row` у sitegen), тому сторінка виглядає і грає так само; стиль — у стилях сайту. Зірочки малює і
обробляє скрипт сайту (`sitegen/src/site.js`): клік тут теж його, а про результат він каже подією `favourite` на `window`
(`{kind, id, on}`).

Версія — у `package.json`; зміни — [CHANGELOG.md](CHANGELOG.md). Як беруться нові пакети —
[docs/dev.uk.md](../../docs/dev.uk.md#нові-пакети).
