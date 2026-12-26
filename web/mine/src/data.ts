// What the site's application answers (siteapp/src/favourites.rs, recent.rs), the page's
// options (sitegen, `my_page`) and the player as this page needs it (web/textplayer).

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
  /** One value for each of the answer's `columns`, empty where there is none. */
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

export interface Favourites {
  columns: string[];
  /** The last marked first. */
  tracks: (Track | Gone)[];
  folders: Folder[];
}

/** A track listened to: when (Unix seconds), where it was left (seconds, 0: from the start) and the list it goes on in. */
export type Heard = Track & { at: number; left: number; page: string | null };

export interface Recent {
  /** Whether the history is kept. */
  on: boolean;
  columns: string[];
  tracks: (Heard | (Gone & { at: number }))[];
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
  recent_empty: string;
  clear: string;
  keep_off: string;
  is_off: string;
  keep_on: string;
}

/** What each page is given. */
export interface Shown {
  text: Text;
  links: (all: HTMLAnchorElement[]) => void;
}

export interface Player {
  /** Another list beside the one it plays: the music goes on until one of its links is clicked. */
  adopt(links: HTMLAnchorElement[]): void;
}

export interface Options {
  root: string;
  view: "favourites" | "recent";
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
    /** Asks it for a change, sent with the session's token; `done`: whether the site made it. */
    mine: CustomEvent<{ path: string; body: object; done: (made: boolean) => void }>;
    /** Asks it to go on with a track in its list. */
    "take-up": CustomEvent<{ page: string; href: string; left: number }>;
  }
}

/** The answer, or why there is none: not signed in, or the site is away. */
export async function load<T>(path: string): Promise<T | "sign_in" | "away"> {
  try {
    const r = await fetch(path, { credentials: "same-origin", cache: "no-store" });
    if (r.status === 401) return "sign_in";
    return r.ok ? ((await r.json()) as T) : "away";
  } catch {
    return "away";
  }
}

/** Whether the site made a change; if not, its script has said so. */
export function change(path: string, body: object): Promise<boolean> {
  return new Promise((done) => window.dispatchEvent(new CustomEvent("mine", { detail: { path, body, done } })));
}

const name = (t: { artist: string; title: string }) => (t.artist ? `${t.artist} — ${t.title}` : t.title);

/** Those with every word of `words` in the name, by name if asked for, else as they came. */
export function pick<T extends Track | Gone>(tracks: T[], words: string, lang: string, byName = false): T[] {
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
export function columnsOf(names: string[], lines: string[][]): { at: number; name: string; width: number }[] {
  return names
    .map((name, at) => ({ at, name, width: lines.reduce((w, l) => Math.max(w, [...(l[at] ?? "")].length), 0) }))
    .filter((c) => c.width > 0);
}

/** Seconds as the site's lists have a length. */
export function clock(s: number): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}

/** A time in the browser's zone: today's — the hours, else the day. */
export function moment(at: number, lang: string): string {
  const d = new Date(at * 1000), now = new Date();
  const two = (n: number) => String(n).padStart(2, "0");
  if (d.toDateString() === now.toDateString()) return new Intl.DateTimeFormat(lang, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(d);
  return `${two(d.getDate())}.${two(d.getMonth() + 1)}.${d.getFullYear()}`;
}
