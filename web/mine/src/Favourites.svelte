<script lang="ts">
  // A user's favourites: folders, then tracks. A star taken off leaves its line where it is
  // until the page is opened again: one more click, and nothing is lost.
  import { SvelteSet } from "svelte/reactivity";
  import { load, pick, type Favourites, type Shown } from "./data";
  import Filter from "./Filter.svelte";
  import List from "./List.svelte";
  import Star from "./Star.svelte";

  let { text, links }: Shown = $props();

  let got = $state.raw<Favourites | "sign_in" | "away" | null>(null);
  const off = new SvelteSet<string>();
  let words = $state("");
  let byName = $state(false);

  const listed = $derived(got && typeof got === "object" ? got : null);
  const lang = document.documentElement.lang;
  const shown = $derived(listed ? pick(listed.tracks, words, lang, byName) : []);
  const counts = $derived(Math.max(1, ...(listed?.folders ?? []).map((f) => String(f.tracks).length)));

  void load<Favourites>("/auth/favourites/list").then((answer) => (got = answer));

  $effect(() => {
    const seen = (e: WindowEventMap["favourite"]) => {
      const key = e.detail.kind + e.detail.id;
      if (e.detail.on) off.delete(key);
      else off.add(key);
    };
    window.addEventListener("favourite", seen);
    return () => window.removeEventListener("favourite", seen);
  });
</script>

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
      <Filter bind:words label={text.filter} />
      <span class="lang">
        {#each [false, true] as order (order)}
          {#if order}<span class="sep">{" |"}</span>{/if}
          <button type="button" class={["acct-btn", byName === order && "cur"]} aria-pressed={byName === order} onclick={() => (byName = order)}
            >{order ? text.by_name : text.newest}</button>
        {/each}
      </span>
    </div>
    <List tracks={shown} all={listed.tracks} columns={listed.columns} {text} {links}>
      {#snippet end(t)}<Star kind="track" id={t.id} on={!off.has("track" + t.id)} {text} />{/snippet}
    </List>
    {#if !shown.length}<p>{text.none}</p>{/if}
  {/if}
  {#if !listed.tracks.length && !listed.folders.length}<p>{text.empty}</p>{/if}
{/if}
