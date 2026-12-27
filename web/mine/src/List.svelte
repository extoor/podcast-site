<script lang="ts" generics="T extends Track | Gone">
  // Tracks as the site's own lists have them (their look is its stylesheet). `cells`: what a line
  // says in each column, by default the track's own; `end`: what stands at its end.
  import type { Snippet } from "svelte";
  import { columnsOf, type Gone, type Track } from "./data";

  let { tracks, all, columns, text, kind = "", cells = (t) => t.columns, links, take, end }: {
    tracks: T[];
    /** Every one there is, shown or not: the columns' widths do not jump with the filter. */
    all: T[];
    columns: string[];
    text: { gone: string };
    /** A class of its own for the site's stylesheet. */
    kind?: string;
    cells?: (t: T & Track) => string[];
    links: (all: HTMLAnchorElement[]) => void;
    /** A click on a track, before the player's: true — taken. */
    take?: (t: T & Track) => boolean;
    end?: Snippet<[T]>;
  } = $props();

  let list = $state<HTMLElement>();
  const shown = $derived(columnsOf(columns, all.map((t) => (t.gone ? [] : cells(t as T & Track)))));
  const widths = $derived(shown.map((c) => `--w-${c.name}:${c.width}ch`).join(";"));
  const digits = $derived(String(tracks.length).length);

  // the player plays what is shown, in this order; the site's script puts its stars
  $effect(() => {
    void tracks;
    if (!list) return;
    links([...list.querySelectorAll<HTMLAnchorElement>("a[data-file]")]);
    window.dispatchEvent(new Event("rows"));
  });

  function click(e: MouseEvent) {
    if (!take || e.button || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    const a = (e.target as Element).closest<HTMLElement>("a[data-track]");
    const t = a && tracks.find((x) => x.id === a.dataset.track);
    if (t && !t.gone && take(t as T & Track)) {
      e.preventDefault();
      e.stopPropagation();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<ol class={["episodes", kind]} style={widths} bind:this={list} onclickcapture={click}>
  {#each tracks as t, i (t.id)}
    <li>
      <span class="num">{String(i + 1).padStart(digits, "0") + ". "}</span>{#if t.gone}<span class="gone" title={text.gone}
          >{t.artist ? `${t.artist} — ` : ""}{t.title}</span
        ><span class="dots"></span><span class="meta note">{text.gone}</span>{:else}{const own = $derived(t as T & Track)}<a
          href={own.href}
          title={own.path}
          data-track={own.id}
          data-file={own.file}
          data-title={own.title}
          data-artist={own.artist}
          data-podcast={own.podcast}
          data-date={own.columns[0]}
          data-size={own.size}
          data-duration={own.duration ?? ""}
          data-format={own.format}
          data-cover={own.cover}
          >{#if own.artist}<span class="artist">{own.artist + " — "}</span>{/if}{own.title}</a
        ><span class="dots"></span><span class="meta"
          >{#each shown as c (c.name)}<span class="m-{c.name}">{cells(own)[c.at]}</span>{/each}</span
        >{/if}{#if end}{@render end(t)}{/if}
    </li>
  {/each}
</ol>
