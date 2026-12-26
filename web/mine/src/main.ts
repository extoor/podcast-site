// The user's own pages (README.md): started by the site's script with the options in the page's
// data block, like the site's other modules.
import { mount, unmount } from "svelte";
import type { Options, Player } from "./data";
import Favourites from "./Favourites.svelte";
import Recent from "./Recent.svelte";

export const version = __VERSION__;

const VIEWS = { favourites: Favourites, recent: Recent };

let shown: Record<string, unknown> | null = null;

/** Puts the page in `root`; again (the site showed it without loading): in place of the last. */
export function attach(options: Options): void {
  if (shown) void unmount(shown);
  shown = null;
  const target = document.querySelector(options.root);
  if (!target) return;
  let player: Player | null = options.use ?? null;
  const links = (all: HTMLAnchorElement[]) => {
    if (player) player.adopt(all);
    else if (all.length && window.TextPlayer) {
      player = window.TextPlayer.attach({ ...options.player, links: all });
      if (player) options.made?.(player);
    }
  };
  shown = mount(VIEWS[options.view], { target, props: { text: options.text, links } });
}
