// What the site's application answers (siteapp/src/favourites.rs), the page's options
// (sitegen, `favourites_page`) and the player as this page needs it (web/textplayer).

/** A line of a list, as the site's own pages have it (sitegen's `Row`). */
export interface Track {
  id: string;
  title: string;
  artist: string;
  gone?: undefined;
  href: string;
  path: string;
  file: string;
  podcast: string;
  size: number;
  duration: number | null;
  format: string;
  cover: string | null;
  /** One value for each of `Listed.columns`, empty where there is none. */
  columns: string[];
}

/** A file that left the library: only its name is known. */
export interface Gone {
  id: string;
  title: string;
  artist: string;
  gone: true;
}

export interface Folder {
  id: string;
  title: string;
  section: string;
  href: string;
  tracks: number;
}

export interface Listed {
  columns: string[];
  /** The last marked first. */
  tracks: (Track | Gone)[];
  folders: Folder[];
}

export interface Text {
  title: string;
  add: string;
  remove: string;
  folders: string;
  tracks: string;
  filter: string;
  newest: string;
  by_name: string;
  empty: string;
  none: string;
  sign_in: string;
  sign_in_link: string;
  away: string;
  gone: string;
}

export interface Player {
  /** Another list beside the one it plays: the music goes on until one of its links is clicked. */
  adopt(links: HTMLAnchorElement[]): void;
}

export interface Options {
  root: string;
  text: Text;
  /** The options of `TextPlayer.attach` but the links. */
  player: object;
  /** The player there is already, kept from page to page; `made` is told the one made here. */
  use?: Player | null;
  made?: (player: Player) => void;
}

declare global {
  interface Window {
    TextPlayer?: { attach(options: object): Player | null };
  }
  interface WindowEventMap {
    /** The site's script marked or unmarked something (sitegen/src/site.js). */
    favourite: CustomEvent<{ kind: "track" | "folder"; id: string; on: boolean }>;
  }
}

/** The answer, or why there is none: not signed in, or the site is away. */
export async function load(): Promise<Listed | "sign_in" | "away"> {
  try {
    const r = await fetch("/auth/favourites/list", { credentials: "same-origin", cache: "no-store" });
    if (r.status === 401) return "sign_in";
    return r.ok ? ((await r.json()) as Listed) : "away";
  } catch {
    return "away";
  }
}

const name = (t: { artist: string; title: string }) => (t.artist ? `${t.artist} — ${t.title}` : t.title);

/** Those with every word of `words` in the name, in the order asked for. */
export function pick<T extends Track | Gone>(tracks: T[], words: string, byName: boolean, lang: string): T[] {
  const want = words.toLocaleLowerCase(lang).split(/\s+/).filter(Boolean);
  const found = tracks.filter((t) => {
    const all = `${name(t)} ${t.gone ? "" : t.podcast}`.toLocaleLowerCase(lang);
    return want.every((w) => all.includes(w));
  });
  if (!byName) return found;
  const order = new Intl.Collator(lang, { numeric: true, sensitivity: "base" });
  return found.toSorted((a, b) => order.compare(name(a), name(b)));
}

/** The columns with anything in them: where each is in a line, its name, its width. */
export function columnsOf(listed: Listed): { at: number; name: string; width: number }[] {
  return listed.columns
    .map((name, at) => {
      const lengths = listed.tracks.map((t) => (t.gone ? 0 : [...(t.columns[at] ?? "")].length));
      return { at, name, width: Math.max(0, ...lengths) };
    })
    .filter((c) => c.width > 0);
}
