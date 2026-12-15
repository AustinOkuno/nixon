<script lang="ts">
  import { toasts } from "../lib/toast.svelte";
</script>

<div class="toasts" role="status" aria-live="polite">
  {#each toasts.items as t (t.id)}
    <div class="toast" class:error={t.kind === "error"}>{t.text}</div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    bottom: 20px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    z-index: 50;
    pointer-events: none;
  }
  .toast {
    background: #26262e;
    color: #f3f3f6;
    padding: 8px 14px;
    border-radius: 8px;
    font-size: 13px;
    box-shadow: var(--shadow-lg);
    animation: in 0.16s ease-out;
  }
  .toast.error {
    background: var(--danger);
    color: #fff;
  }
  @keyframes in {
    from {
      transform: translateY(6px);
      opacity: 0;
    }
  }
</style>
