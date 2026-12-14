# Changelog

All notable changes to keynav, the keyboard navigation over a list of links. Versions
follow [Semantic Versioning](https://semver.org/). The version lives in one place,
`VERSION` in `keynav.js`; CI checks that every change to the file raises it and that
this file starts with it.

## 0.4.0

- Attached again (a site that shows its pages without loading them), the new options replace
  the old: one listener for the keys, whatever the number of pages.
- `go(url)`: how Backspace opens the page above (default: `location.href`); `from`: the path of
  the page this one was reached from (default: the referrer's), whose link is selected.

## 0.3.0

- Waits while a textplayer window is detached into its own window (`data-tp-detached`
  on `<html>`), as it does while one is open on the page.

## 0.2.0

- Trees of nested lists (a header with `aria-expanded` over a sublist): only what is
  shown is moved through; → opens a closed header, ← closes an open one or goes from an
  item up to the header of its list.

## 0.1.0

- ↑ ↓, Home, End move the selection over the links, Enter opens the selected one (a
  real focused link), Backspace goes back; coming back from a sub-page selects the link
  that led there; waits while a textplayer window is open.
