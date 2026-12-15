<script lang="ts">
  import { focusOnMount } from "../lib/focus";
  import ConfirmDialog from "../components/ConfirmDialog.svelte";
  import Icon from "../components/Icon.svelte";
  import { api, errorText } from "../lib/api";
  import { toasts } from "../lib/toast.svelte";
  import type { Snippet } from "../lib/types";

  let snippets = $state<Snippet[]>([]);
  let loaded = $state(false);
  let editingId = $state<number | null>(null);
  let trigger = $state("");
  let expansion = $state("");
  let pendingDelete = $state<Snippet | null>(null);
  let confirmDelete = $state(false);

  async function load() {
    try {
      snippets = await api.listSnippets();
    } catch (e) {
      toasts.show(errorText(e), "error");
    }
    loaded = true;
  }
  $effect(() => void load());

  function edit(s: Snippet | null) {
    editingId = s?.id ?? 0;
    trigger = s?.trigger ?? "";
    expansion = s?.expansion ?? "";
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!trigger.trim() || !expansion) return;
    try {
      await api.upsertSnippet({ id: editingId ?? 0, trigger: trigger.trim(), expansion });
      editingId = null;
      await load();
    } catch (err) {
      toasts.show(errorText(err), "error");
    }
  }

  async function remove(s: Snippet) {
    try {
      await api.deleteSnippet(s.id);
      snippets = snippets.filter((x) => x.id !== s.id);
    } catch (err) {
      toasts.show(errorText(err), "error");
    }
  }
</script>

{#snippet editor()}
  <form class="editor" onsubmit={save}>
    <label class="field">
      <span>When I say</span>
      <input type="text" bind:value={trigger} placeholder="e.g. my calendar link" {@attach focusOnMount} required />
    </label>
    <label class="field">
      <span>Insert</span>
      <textarea rows="3" bind:value={expansion} placeholder="e.g. https://cal.com/you" required></textarea>
    </label>
    <div class="row buttons">
      <button class="btn" type="button" onclick={() => (editingId = null)}>Cancel</button>
      <button class="btn primary" type="submit" disabled={!trigger.trim() || !expansion}>Save</button>
    </div>
  </form>
{/snippet}

<div class="page">
  <header class="page-header">
    <div>
      <h1>Snippets</h1>
      <p>Say a trigger phrase and Nixon types the saved text instead.</p>
    </div>
    <button class="btn primary" type="button" onclick={() => edit(null)} disabled={editingId === 0}>
      <Icon name="plus" size={15} /> New snippet
    </button>
  </header>

  {#if editingId === 0}
    <div class="card card-pad">{@render editor()}</div>
  {/if}

  {#if loaded && snippets.length === 0 && editingId !== 0}
    <div class="card empty">
      <strong>No snippets yet</strong>
      Save links, addresses and replies you type often, then just say the trigger.
    </div>
  {:else if snippets.length > 0}
    <ul class="card list">
      {#each snippets as s (s.id)}
        <li>
          {#if editingId === s.id}
            <div class="pad">{@render editor()}</div>
          {:else}
            <div class="snippet">
              <div class="trigger">“{s.trigger}”</div>
              <span class="arrow faint" aria-label="expands to"><Icon name="arrowRight" size={15} /></span>
              <div class="expansion grow">{s.expansion}</div>
              <button class="btn ghost icon" type="button" aria-label="Edit {s.trigger}" onclick={() => edit(s)}>
                <Icon name="edit" size={15} />
              </button>
              <button
                class="btn ghost icon"
                type="button"
                aria-label="Delete {s.trigger}"
                onclick={() => {
                  pendingDelete = s;
                  confirmDelete = true;
                }}>
                <Icon name="trash" size={15} />
              </button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<ConfirmDialog
  bind:open={confirmDelete}
  title="Delete this snippet?"
  message="“{pendingDelete?.trigger ?? ''}” will no longer expand."
  confirmLabel="Delete"
  danger
  onconfirm={() => pendingDelete && remove(pendingDelete)} />

<style>
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .pad {
    padding: 14px 16px;
  }
  .snippet {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 11px 10px 11px 16px;
  }
  .trigger {
    font-weight: 600;
    width: 200px;
    flex: 0 0 auto;
    padding-top: 5px;
  }
  .arrow {
    padding-top: 7px;
  }
  .expansion {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text-2);
    padding-top: 5px;
  }
  .editor {
    display: grid;
    grid-template-columns: 220px 1fr;
    gap: 10px 12px;
    align-items: start;
  }
  .buttons {
    grid-column: 1 / -1;
    justify-content: flex-end;
  }
</style>
