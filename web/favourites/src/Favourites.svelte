<script lang="ts">
  // The page of a user's favourites: folders, then tracks, in the site's own lists (their
  // look is the site's stylesheet, web/favourites has none). A star taken off leaves its line
  // where it is until the page is opened again: one more click, and nothing is lost.
  import { SvelteSet } from "svelte/reactivity";
  import { columnsOf, load, pick, type Listed, type Options } from "./data";
  import Star from "./Star.svelte";

  let { text, links }: { text: Options["text"]; links: (all: HTMLAnchorElement[]) => void } = $props();

  let got = $state.raw<Listed | "sign_in" | "away" | null>(null);
  const off = new SvelteSet<string>();
  let words = $state("");
  let byName = $state(false);
  let list = $state<HTMLElement>();

  const listed = $derived(got && typeof got === "object" ? got : null);
  const lang = document.documentElement.lang;
  const shown = $derived(listed ? pick(listed.tracks, words, byName, lang) : []);
  const columns = $derived(listed ? columnsOf(listed) : []);
  const widths = $derived(columns.map((c) => `--w-${c.name}:${c.width}ch`).join(";"));
  const digits = $derived(String(shown.length).length);
  const counts = $derived(Math.max(1, ...(listed?.folders ?? []).map((f) => String(f.tracks).length)));

  void load().then((answer) => (got = answer));

  $effect(() => {
    const seen = (e: WindowEventMap["favourite"]) => {
      const key = e.detail.kind + e.detail.id;
      if (e.detail.on) off.delete(key);
      else off.add(key);
    };
    window.addEventListener("favourite", seen);
    return () => window.removeEventListener("favourite", seen);
  });

  // the player plays what is shown, in this order
  $effect(() => {
    void shown;
    if (list) links([...list.querySelectorAll<HTMLAnchorElement>("a[data-file]")]);
  });
</script>

{#if !listed || !(listed.tracks.length || listed.folders.length)}
  <h2>{text.title.toUpperCase()}</h2>
{/if}
{#if got === "sign_in"}
  <p>{text.sign_in} <a href="/auth/google">{text.sign_in_link}</a></p>
{:else if got === "away"}
  <p>{text.away}</p>
{:else if listed}
  {#if listed.folders.length}
    <h2>{text.folders.toUpperCase()}</h2>
    <ul style="--w-n:{counts}ch">
      {#each listed.folders as f (f.id)}
        <li>
          <a href={f.href} title={f.section}>{f.title}</a><span class="dots"></span><span class="n">{f.tracks}</span><Star
            kind="folder"
            id={f.id}
            on={!off.has("folder" + f.id)}
            {text}
          />
        </li>
      {/each}
    </ul>
  {/if}
  {#if listed.tracks.length}
    <h2>{text.tracks.toUpperCase()}</h2>
    <div class="fav-bar">
      <div class="search">
        <span class="brk">[</span><input
          bind:value={words}
          type="text"
          maxlength="100"
          autocomplete="off"
          spellcheck="false"
          placeholder={text.filter}
          aria-label={text.filter}
        /><span class="brk">]</span>
      </div>
      <span class="lang">
        {#each [false, true] as order (order)}
          {#if order}<span class="sep">{" |"}</span>{/if}
          <button type="button" class={["acct-btn", byName === order && "cur"]} aria-pressed={byName === order} onclick={() => (byName = order)}
            >{order ? text.by_name : text.newest}</button>
        {/each}
      </span>
    </div>
    <ol class="episodes" style={widths} bind:this={list}>
      {#each shown as t, i (t.id)}
        <li>
          <span class="num">{String(i + 1).padStart(digits, "0") + ". "}</span>{#if t.gone}<span class="gone" title={text.gone}
              >{t.artist ? `${t.artist} — ` : ""}{t.title}</span
            ><span class="dots"></span><span class="meta note">{text.gone}</span>{:else}<a
              href={t.href}
              title={t.path}
              data-track={t.id}
              data-file={t.file}
              data-title={t.title}
              data-artist={t.artist}
              data-podcast={t.podcast}
              data-date={t.columns[0]}
              data-size={t.size}
              data-duration={t.duration ?? ""}
              data-format={t.format}
              data-cover={t.cover}
              >{#if t.artist}<span class="artist">{t.artist + " — "}</span>{/if}{t.title}</a
            ><span class="dots"></span><span class="meta"
              >{#each columns as c (c.name)}<span class="m-{c.name}">{t.columns[c.at]}</span>{/each}</span
            >{/if}<Star kind="track" id={t.id} on={!off.has("track" + t.id)} {text} />
        </li>
      {/each}
    </ol>
    {#if !shown.length}<p>{text.none}</p>{/if}
  {/if}
  {#if !listed.tracks.length && !listed.folders.length}<p>{text.empty}</p>{/if}
{/if}
