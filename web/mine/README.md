**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

# mine

The signed-in user's own pages, played by the site's player: favourites (`/favourites/`: folders and tracks marked with a
star) and recent (`/recent/`: what was listened to and where it was left). TypeScript and [Svelte](https://svelte.dev); one plain script, `window.Mine`, no request to
anybody but the site.

```sh
npm ci            # what package-lock.json names; no package's script runs (.npmrc)
npm run check     # types
npm run build     # dist/mine.js
```

`Mine.attach(options)`: `view` — `favourites` or `recent`, `root` — the element it fills, `text` — the page's texts (sitegen's `FavouritesText`),
`player` — the options of `TextPlayer.attach`, `use` and `made` — the player there is and the one made here, as in
[localfiles](../localfiles/README.md). The site's script starts it with the options in the page's data block.

The data is the application's (`GET /auth/favourites/list`, `/auth/recent`; `siteapp/src/favourites.rs`, `recent.rs`), its lines are those of
the site's own lists (sitegen's `Row`), so the page looks and plays the same; its style is the site's stylesheet.
The stars are the site script's (`sitegen/src/site.js`): it takes the click here too and says what came of it by the event
`favourite` on `window` (`{kind, id, on}`).

The version is in `package.json`; changes — [CHANGELOG.md](CHANGELOG.md). How new packages are taken —
[docs/dev.md](../../docs/dev.md#new-packages).
