<script lang="ts">
  // The star at a line's end. The site's script takes its click (sitegen/src/site.js, as in
  // every list) and says what came of it by the event `favourite`; here it is only drawn.
  let { kind, id, on, text }: { kind: "track" | "folder"; id: string; on: boolean; text: { add: string; remove: string } } =
    $props();
  const label = $derived(on ? text.remove : text.add);
</script>

<button type="button" class="fav" data-kind={kind} data-id={id} aria-pressed={on} aria-label={label} title={label}
  >{on ? "★" : "☆"}</button>
