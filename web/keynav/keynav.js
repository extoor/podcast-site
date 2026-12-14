/*!
 * keynav — keyboard navigation over a list of links, terminal style.
 *   ↑ ↓ (and Home / End) move the selection, Enter opens the selected link
 *   (it is a real focused link, so Enter is a native click), Backspace goes back.
 *   A tree of nested lists (a header with aria-expanded over a sublist): only what is
 *   shown is moved through; → opens a closed header, ← closes an open one, or goes from
 *   an item up to the header of its list.
 * No dependencies. MIT License.
 *
 * Usage: load this file, then call
 *   KeyNav.attach({ items: "ul li > a:first-child", back: "/" });
 *
 * This file may be inlined into a page: it must never contain a closing script tag.
 */
(function (global) {
  "use strict";

  // the module's version (semver); every change raises it, see CHANGELOG.md
  const VERSION = "0.4.0";

  /**
   * options:
   *   items  — CSS selector of the links to move through (in document order);
   *   back   — URL to open on Backspace (omit on the top-level page);
   *   paused — function: true while another widget owns the keyboard
   *            (default: a visible textplayer window, or one detached);
   *   go     — function(url) that opens a page (default: location.href = url; a site
   *            that shows its pages without loading them passes its own);
   *   from   — the path of the page this one was reached from (default: the referrer's).
   * Attached again (the site showed another page without loading it), the new options
   * replace the old: one listener for the keys, whatever the number of pages.
   */
  let o = null;
  function attach(options) {
    const doc = global.document;
    const first = !o;
    o = Object.assign({
      items: "a",
      back: null,
      // a textplayer window open on the page, or detached into its own window
      paused: () => !!doc.querySelector(".tp-overlay:not([hidden])") || doc.documentElement.hasAttribute("data-tp-detached"),
      go: (url) => { global.location.href = url; },
      from: null,
    }, options);
    // the items shown (not in a closed part of a tree)
    const items = () => [...doc.querySelectorAll(o.items)].filter((a) => a.getClientRects().length);
    // the header over an item's list: the aria-expanded element of the enclosing <li>
    const parentOf = (a) => {
      const li = a.closest("li"), up = li && li.parentElement && li.parentElement.closest("li");
      return up && up.querySelector(":scope > [aria-expanded]");
    };

    const select = (a) => {
      if (!a) return;
      a.focus({ preventScroll: true });
      a.scrollIntoView({ block: "nearest" });
    };

    // Coming back from a sub-page: select the link that led there.
    try {
      const from = o.from ? new URL(o.from, global.location.href) : doc.referrer && new URL(doc.referrer);
      if (from && from.origin === global.location.origin && from.pathname !== global.location.pathname) {
        select(items().find((a) => new URL(a.href, global.location.href).pathname === from.pathname));
      }
    } catch { /* no usable referrer */ }

    if (!first) return;
    doc.addEventListener("keydown", (e) => {
      if (e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented || o.paused()) return;
      const t = e.target;
      if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return;

      const list = items();
      const i = list.indexOf(doc.activeElement);
      let next;
      switch (e.key) {
        case "ArrowDown": next = i < 0 ? list[0] : list[Math.min(i + 1, list.length - 1)]; break;
        case "ArrowUp": next = i < 0 ? list[list.length - 1] : list[Math.max(i - 1, 0)]; break;
        case "ArrowRight":
          if (!t || t.getAttribute("aria-expanded") !== "false") return;
          e.preventDefault();
          t.click();
          return;
        case "ArrowLeft":
          if (!t || !list.includes(t)) return;
          if (t.getAttribute("aria-expanded") === "true") { e.preventDefault(); t.click(); return; }
          next = parentOf(t);
          if (!next) return;
          break;
        case "Home": next = list[0]; break;
        case "End": next = list[list.length - 1]; break;
        case "Backspace":
          if (!o.back) return;
          e.preventDefault();
          o.go(o.back);
          return;
        default:
          return;   // Enter: the focused link handles it natively
      }
      e.preventDefault();
      select(next);
    });
  }

  global.KeyNav = { attach, version: VERSION };
})(typeof window !== "undefined" ? window : globalThis);
