<script lang="ts">
  import { focusOnMount } from "../lib/focus";
  import ConfirmDialog from "../components/ConfirmDialog.svelte";
  import Icon from "../components/Icon.svelte";
  import { api, errorText } from "../lib/api";
  import { toasts } from "../lib/toast.svelte";
  import type { DictEntry } from "../lib/types";

  let entries = $state<DictEntry[]>([]);
  let loaded = $state(false);
  let filter = $state("");

  // Editor state: id 0 = adding a new word.
  let editingId = $state<number | null>(null);
  let word = $state("");
  let variants = $state("");
  let pendingDelete = $state<DictEntry | null>(null);
  let confirmDelete = $state(false);

  async function load() {
    try {
      entries = await api.listDictionary();
    } catch (e) {
      toasts.show(errorText(e), "error");
    }
    loaded = true;
  }
  $effect(() => void load());

  const shown = $derived(
    [...entries]
      .filter((e) => {
        const q = filter.trim().toLowerCase();
        return !q || e.word.toLowerCase().includes(q) || e.sounds_like.some((s) => s.toLowerCase().includes(q));
      })
      .sort((a, b) => a.word.localeCompare(b.word, undefined, { sensitivity: "base" })),
  );

  function edit(e: DictEntry | null) {
    editingId = e?.id ?? 0;
    word = e?.word ?? "";
    variants = e?.sounds_like.join(", ") ?? "";
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const w = word.trim();
    if (!w) return;
    const existing = entries.find((x) => x.id === editingId);
    const entry: DictEntry = {
      id: editingId ?? 0,
      word: w,
      sounds_like: variants
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
      auto_learned: existing?.auto_learned ?? false,
    };
    try {
      await api.upsertDictionary(entry);
      editingId = null;
      await load();
    } catch (err) {
      toasts.show(errorText(err), "error");
    }
  }

  async function remove(e: DictEntry) {
    try {
      await api.deleteDictionary(e.id);
      entries = entries.filter((x) => x.id !== e.id);
    } catch (err) {
      toasts.show(errorText(err), "error");
    }
  }
</script>

{#snippet editor()}
  <form class="editor" onsubmit={save}>
    <label class="field">
      <span>Word or name</span>
      <input type="text" bind:value={word} placeholder="e.g. Okuno" {@attach focusOnMount} required />
    </label>
    <label class="field grow">
      <span>Sounds like <span class="faint">(optional, comma-separated)</span></span>
      <input type="text" bind:value={variants} placeholder="e.g. oh kuno, okono" />
    </label>
    <div class="row buttons">
      <button class="btn" type="button" onclick={() => (editingId = null)}>Cancel</button>
      <button class="btn primary" type="submit" disabled={!word.trim()}>Save</button>
    </div>
  </form>
{/snippet}

<div class="page">
  <header class="page-header">
    <div>
      <h1>Dictionary</h1>
      <p>Names, jargon and spellings Nixon should always get right.</p>
    </div>
    <button class="btn primary" type="button" onclick={() => edit(null)} disabled={editingId === 0}>
      <Icon name="plus" size={15} /> Add word
    </button>
  </header>

  {#if editingId === 0}
    <div class="card card-pad">{@render editor()}</div>
  {/if}

  {#if entries.length > 6}
    <div>
      <label class="sr-only" for="dict-filter">Filter words</label>
      <input id="dict-filter" type="search" placeholder="Filter words" bind:value={filter} />
    </div>
  {/if}

  {#if loaded && entries.length === 0 && editingId !== 0}
    <div class="card empty">
      <strong>Your dictionary is empty</strong>
      Add words here, or correct a dictation after it's inserted and Nixon will learn it.
    </div>
  {:else if entries.length > 0}
    <ul class="card list">
      {#each shown as e (e.id)}
        <li>
          {#if editingId === e.id}
            <div class="pad">{@render editor()}</div>
          {:else}
            <div class="entry">
              <div class="grow">
                <div class="row">
                  <span class="word">{e.word}</span>
                  {#if e.auto_learned}
                    <span class="badge accent" title="Learned from one of your corrections">
                      <Icon name="sparkles" size={11} /> Auto-learned
                    </span>
                  {/if}
                </div>
                {#if e.sounds_like.length}
                  <div class="variants">
                    <span class="faint small">sounds like</span>
                    {#each e.sounds_like as v (v)}<span class="badge">{v}</span>{/each}
                  </div>
                {/if}
              </div>
              <button class="btn ghost icon" type="button" aria-label="Edit {e.word}" onclick={() => edit(e)}>
                <Icon name="edit" size={15} />
              </button>
              <button
                class="btn ghost icon"
                type="button"
                aria-label="Delete {e.word}"
                onclick={() => {
                  pendingDelete = e;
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
  title="Delete “{pendingDelete?.word ?? ''}”?"
  message="Nixon will stop correcting this word. You can add it again any time."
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
  .entry {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 10px 10px 10px 16px;
  }
  .pad {
    padding: 14px 16px;
  }
  .word {
    font-weight: 600;
  }
  .variants {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
    margin-top: 4px;
  }
  .editor {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    flex-wrap: wrap;
  }
  .editor .field:first-child {
    width: 200px;
  }
  .editor .grow {
    min-width: 220px;
  }
  .buttons {
    margin-left: auto;
  }
</style>
