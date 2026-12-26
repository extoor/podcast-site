// The page of a user's favourites (README.md): started by the site's script with the options
// in the page's data block, like the site's other modules.
import { mount, unmount } from "svelte";
import type { Options, Player } from "./data";
import Favourites from "./Favourites.svelte";

export const version = __VERSION__;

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
  shown = mount(Favourites, { target, props: { text: options.text, links } });
}
