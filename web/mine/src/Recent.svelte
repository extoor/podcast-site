<script lang="ts">
  // What the user listened to, the last first: when, and where it was left. A click goes on with
  // the track in the list it was played from (the site's script: the event `take-up`).
  import { change, clock, load, moment, pick, type Heard, type Recent, type Shown } from "./data";
  import Filter from "./Filter.svelte";
  import List from "./List.svelte";

  let { text, links }: Shown = $props();

  let got = $state.raw<Recent | "sign_in" | "away" | null>(null);
  let words = $state("");
  let busy = $state(false);

  const listed = $derived(got && typeof got === "object" ? got : null);
  const lang = document.documentElement.lang;
  const shown = $derived(listed ? pick(listed.tracks, words, lang) : []);

  const ask = () => load<Recent>("/auth/recent").then((answer) => (got = answer));
  void ask();

  // when in place of the date; of one left half way — the place before its length
  const cells = (t: Heard) => [moment(t.at, lang), t.left ? `${clock(t.left)} / ${t.columns[1]}` : (t.columns[1] ?? ""), ...t.columns.slice(2)];

  function take(t: Heard): boolean {
    if (!t.page) return false;
    window.dispatchEvent(new CustomEvent("take-up", { detail: { page: t.page, href: t.href, left: t.left } }));
    return true;
  }

  async function set(path: string, body: object) {
    busy = true;
    if (await change(path, body)) await ask();
    busy = false;
  }
</script>

{#if got === "sign_in"}
  <p>{text.sign_in} <a href="/auth/google">{text.sign_in_link}</a></p>
{:else if got === "away"}
  <p>{text.away}</p>
{:else if listed}
  {#if listed.tracks.length}
    <div class="fav-bar"><Filter bind:words label={text.filter} /></div>
    <List tracks={shown} all={listed.tracks} columns={listed.columns} {text} {links} {cells} {take} kind="heard" />
    {#if !shown.length}<p>{text.none}</p>{/if}
  {:else}
    <p>{listed.on ? text.recent_empty : text.is_off}</p>
  {/if}
  <p class="fav-foot">
    {#if listed.on}
      {#if listed.tracks.length}
        <button type="button" class="lf-btn" disabled={busy} onclick={() => set("/auth/recent/forget", {})}>[ {text.clear} ]</button>
      {/if}
      <button type="button" class="lf-btn" disabled={busy} onclick={() => set("/auth/recent/keep", { on: false })}>[ {text.keep_off} ]</button>
    {:else}
      <button type="button" class="lf-btn" disabled={busy} onclick={() => set("/auth/recent/keep", { on: true })}>[ {text.keep_on} ]</button>
    {/if}
  </p>
{/if}
