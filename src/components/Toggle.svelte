<script lang="ts">
  let {
    checked = $bindable(false),
    label,
    disabled = false,
  }: { checked?: boolean; label: string; disabled?: boolean } = $props();
</script>

<button
  type="button"
  role="switch"
  class="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => (checked = !checked)}><span></span></button>

<style>
  .switch {
    position: relative;
    width: 36px;
    height: 21px;
    flex: 0 0 auto;
    border-radius: 999px;
    border: none;
    padding: 0;
    background: var(--border-strong);
    cursor: pointer;
    transition: background 0.15s;
  }
  .switch[aria-checked="true"] {
    background: var(--accent);
  }
  .switch:disabled {
    opacity: 0.5;
    cursor: default;
  }
  span {
    position: absolute;
    top: 2.5px;
    left: 2.5px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.25);
    transition: transform 0.15s;
  }
  .switch[aria-checked="true"] span {
    transform: translateX(15px);
  }
</style>
