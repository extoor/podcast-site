[English](README.md) | [Українська](README.uk.md) | **Русский**

# mine

Собственные страницы вошедшего пользователя, играет плеер сайта: избранное (`/favourites/`: папки и треки, отмеченные
звёздочкой) и недавнее (`/recent/`: что слушали и где остановились). TypeScript и [Svelte](https://svelte.dev); один обычный скрипт, `window.Mine`, без запросов куда-либо,
кроме сайта.

```sh
npm ci            # то, что названо в package-lock.json; скрипты пакетов не запускаются (.npmrc)
npm run check     # типы
npm run build     # dist/mine.js
```

`Mine.attach(options)`: `view` — `favourites` или `recent`, `root` — элемент, который он заполняет, `text` — тексты страницы (`FavouritesText` в sitegen),
`player` — опции `TextPlayer.attach`, `use` и `made` — имеющийся плеер и созданный здесь, как в
[localfiles](../localfiles/README.ru.md). Запускает его скрипт сайта с опциями из блока данных страницы.

Данные даёт приложение (`GET /auth/favourites/list`, `/auth/recent`; `siteapp/src/favourites.rs`, `recent.rs`), строки те же, что в списках сайта
(`Row` в sitegen), поэтому страница выглядит и играет так же; стиль — в стилях сайта. Звёздочки рисует и
обрабатывает скрипт сайта (`sitegen/src/site.js`): клик здесь тоже его, а о результате он говорит событием `favourite` на
`window` (`{kind, id, on}`).

Версия — в `package.json`; изменения — [CHANGELOG.md](CHANGELOG.md). Как берутся новые пакеты —
[docs/dev.ru.md](../../docs/dev.ru.md#новые-пакеты).
