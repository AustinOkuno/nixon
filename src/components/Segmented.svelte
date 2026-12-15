<script lang="ts" generics="T extends string">
  let {
    value = $bindable(),
    options,
    label,
  }: { value: T; options: { value: T; label: string }[]; label: string } = $props();
  const name = $props.id();
</script>

<div class="seg" role="radiogroup" aria-label={label}>
  {#each options as o (o.value)}
    <label class:checked={value === o.value}>
      <input class="sr-only" type="radio" {name} value={o.value} bind:group={value} />
      {o.label}
    </label>
  {/each}
</div>

<style>
  .seg {
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--border);
  }
  label {
    padding: 4px 12px;
    border-radius: 5px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-2);
    cursor: pointer;
    white-space: nowrap;
  }
  label:hover {
    color: var(--text);
  }
  label.checked {
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow), 0 0 0 1px var(--border);
  }
  label:has(:focus-visible) {
    box-shadow: var(--focus);
  }
</style>
