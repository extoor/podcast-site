<script lang="ts">
  // Words to look for in the list under it.
  let { words = $bindable(), label }: { words: string; label: string } = $props();
</script>

<div class="search">
  <span class="brk">[</span><input
    bind:value={words}
    type="text"
    maxlength="100"
    autocomplete="off"
    spellcheck="false"
    placeholder={label}
    aria-label={label}
  /><span class="brk">]</span>
</div>
