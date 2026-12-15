<script lang="ts">
  // In-app confirmation (never window.confirm). Native <dialog> gives focus trapping and Esc.
  let {
    open = $bindable(false),
    title,
    message,
    confirmLabel = "Confirm",
    danger = false,
    onconfirm,
  }: {
    open?: boolean;
    title: string;
    message: string;
    confirmLabel?: string;
    danger?: boolean;
    onconfirm: () => void;
  } = $props();

  const uid = $props.id();
  let dialog: HTMLDialogElement | undefined = $state();

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    if (!open && dialog.open) dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="{uid}-title"
  aria-describedby="{uid}-msg"
  onclose={() => (open = false)}
  onclick={(e) => e.target === dialog && (open = false)}>
  <div class="body">
    <h2 id="{uid}-title">{title}</h2>
    <p id="{uid}-msg">{message}</p>
    <div class="actions">
      <button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
      <button
        class="btn {danger ? 'danger solid' : 'primary'}"
        type="button"
        onclick={() => {
          open = false;
          onconfirm();
        }}>{confirmLabel}</button>
    </div>
  </div>
</dialog>

<style>
  dialog {
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 0;
    width: min(400px, calc(100vw - 32px));
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow-lg);
  }
  dialog::backdrop {
    background: rgb(10 10 20 / 0.35);
    backdrop-filter: blur(2px);
  }
  dialog[open] {
    animation: pop 0.14s ease-out;
  }
  @keyframes pop {
    from {
      transform: scale(0.97);
      opacity: 0;
    }
  }
  .body {
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  p {
    color: var(--text-2);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 12px;
  }
</style>
