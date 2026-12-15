<script lang="ts">
  // Shows "Ctrl+Meta" as <kbd>Ctrl</kbd> + <kbd>Win</kbd>, using the OS name for Meta.
  let { chord }: { chord: string } = $props();
  const isWindows = typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);
  const label = (k: string) => (k === "Meta" ? (isWindows ? "Win" : "Super") : k);
  const keys = $derived(chord.split("+").filter(Boolean));
</script>

<span class="keys">
  {#each keys as k, i (i)}
    {#if i > 0}<span class="plus" aria-hidden="true">+</span>{/if}<kbd>{label(k)}</kbd>
  {/each}
</span>

<style>
  .keys {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-wrap: wrap;
  }
  .plus {
    color: var(--text-3);
    font-size: 12px;
  }
</style>
