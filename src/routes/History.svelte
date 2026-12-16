<script lang="ts">
  import { focusOnMount } from "../lib/focus";
  import ConfirmDialog from "../components/ConfirmDialog.svelte";
  import Icon from "../components/Icon.svelte";
  import { api, errorText, subscribe } from "../lib/api";
  import { debounce } from "../lib/debounce";
  import { clockTime, dayLabel } from "../lib/format";
  import { toasts } from "../lib/toast.svelte";
  import type { HistoryEntry } from "../lib/types";
  import { CATEGORY_LABELS } from "../lib/tones";

  const PAGE = 50;

  let query = $state("");
  let rows = $state<HistoryEntry[]>([]);
  let loading = $state(true);
  let hasMore = $state(false);
  let expanded = $state<number | null>(null);
  let editing = $state<number | null>(null);
  let draft = $state("");
  let confirmClear = $state(false);
  let pendingDelete = $state<HistoryEntry | null>(null);
  let confirmDelete = $state(false);
  let now = $state(Date.now());

  async function load(append = false) {
    const offset = append ? rows.length : 0;
    try {
      const page = await api.listHistory(query, PAGE, offset);
      rows = append ? [...rows, ...page] : page;
      hasMore = page.length === PAGE;
      now = Date.now();
    } catch (e) {
      toasts.show(errorText(e), "error");
    } finally {
      loading = false;
    }
  }

  const search = debounce(() => void load(), 250);

  $effect(() => {
    void load();
    return subscribe("history-changed", () => {
      if (editing === null) void load();
    });
  });

  const groups = $derived.by(() => {
    const out: { label: string; items: HistoryEntry[] }[] = [];
    for (const r of rows) {
      const label = dayLabel(r.created_at, now);
      if (out.at(-1)?.label !== label) out.push({ label, items: [] });
      out.at(-1)!.items.push(r);
    }
    return out;
  });

  async function act(fn: () => Promise<unknown>, ok?: string) {
    try {
      await fn();
      if (ok) toasts.show(ok);
    } catch (e) {
      toasts.show(errorText(e), "error");
    }
  }

  function startEdit(h: HistoryEntry) {
    editing = h.id;
    draft = h.cleaned;
  }

  async function saveEdit(h: HistoryEntry) {
    const text = draft;
    await act(async () => {
      await api.updateHistory(h.id, text);
      h.cleaned = text;
      editing = null;
    }, "Saved");
  }

  async function remove(h: HistoryEntry) {
    await act(async () => {
      await api.deleteHistory(h.id);
      rows = rows.filter((r) => r.id !== h.id);
    });
  }

  const category = (c: string) => CATEGORY_LABELS[c as keyof typeof CATEGORY_LABELS] ?? c;
</script>

<div class="page">
  <header class="page-header">
    <div>
      <h1>History</h1>
      <p>Everything you dictated, raw and cleaned. Stays on this computer.</p>
    </div>
    <button class="btn danger" type="button" disabled={rows.length === 0 && !query} onclick={() => (confirmClear = true)}>
      <Icon name="trash" size={15} /> Clear all
    </button>
  </header>

  <div class="search">
    <Icon name="search" size={16} />
    <label class="sr-only" for="history-search">Search history</label>
    <input
      id="history-search"
      type="search"
      placeholder="Search dictations"
      bind:value={query}
      oninput={() => search()} />
  </div>

  {#if !loading && rows.length === 0}
    <div class="card empty">
      {#if query}
        <strong>No matches</strong>Nothing you dictated contains “{query}”.
      {:else}
        <strong>No history yet</strong>Your dictations will show up here.
      {/if}
    </div>
  {/if}

  {#each groups as g (g.label)}
    <section aria-label={g.label}>
      <h2 class="section-title">{g.label}</h2>
      <ul class="card list">
        {#each g.items as h (h.id)}
          {@const open = expanded === h.id}
          <li class:open>
            <button
              type="button"
              class="summary"
              aria-expanded={open}
              aria-controls="h-{h.id}"
              onclick={() => {
                expanded = open ? null : h.id;
                editing = null;
              }}>
              <span class="time">{clockTime(h.created_at)}</span>
              <span class="app" title={category(h.category)}>{h.app}</span>
              <span class="preview">{h.cleaned}</span>
              {#if h.kind === "command"}<span class="badge accent">Command</span>{/if}
              <span class="chev" aria-hidden="true"><Icon name="chevron" size={15} /></span>
            </button>
            {#if open}
              <div class="detail" id="h-{h.id}">
                <div class="compare">
                  <div>
                    <div class="lbl">What you said</div>
                    <p class="raw">{h.raw}</p>
                  </div>
                  <div>
                    <div class="lbl">{h.kind === "command" ? "Result" : "Inserted"}</div>
                    {#if editing === h.id}
                      <label class="sr-only" for="edit-{h.id}">Edit cleaned text</label>
                      <textarea id="edit-{h.id}" rows="4" bind:value={draft} {@attach focusOnMount}
                        onkeydown={(e) => {
                          if (e.key === "Escape") editing = null;
                          if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) void saveEdit(h);
                        }}></textarea>
                    {:else}
                      <p class="cleaned">{h.cleaned}</p>
                    {/if}
                  </div>
                </div>
                <div class="actions">
                  <span class="faint small grow">
                    {category(h.category)} · {h.words} words · {(h.duration_ms / 1000).toFixed(1)} s spoken{#if h.total_ms || h.stt_ms}
                    · speech {h.stt_ms} ms · {h.used_llm ? `Claude ${h.llm_ms} ms` : "rules cleanup"}{/if}
                  </span>
                  {#if editing === h.id}
                    <button class="btn sm" type="button" onclick={() => (editing = null)}>Cancel</button>
                    <button class="btn sm primary" type="button" onclick={() => saveEdit(h)}>Save</button>
                  {:else}
                    <button class="btn sm" type="button" onclick={() => act(() => api.copyText(h.cleaned), "Copied")}>
                      <Icon name="copy" size={14} /> Copy
                    </button>
                    <button class="btn sm" type="button" onclick={() => act(() => api.reinsert(h.cleaned))}>
                      <Icon name="insert" size={14} /> Re-insert
                    </button>
                    <button class="btn sm" type="button" onclick={() => startEdit(h)}>
                      <Icon name="edit" size={14} /> Edit
                    </button>
                    <button class="btn sm danger" type="button" aria-label="Delete" onclick={() => {
                        pendingDelete = h;
                        confirmDelete = true;
                      }}>
                      <Icon name="trash" size={14} />
                    </button>
                  {/if}
                </div>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/each}

  {#if hasMore}
    <button class="btn more" type="button" onclick={() => load(true)}>Load more</button>
  {/if}
</div>

<ConfirmDialog
  bind:open={confirmClear}
  title="Clear all history?"
  message="This permanently deletes every dictation in your history. Stats are kept."
  confirmLabel="Clear history"
  danger
  onconfirm={() => act(async () => {
    await api.clearHistory();
    rows = [];
  }, "History cleared")} />

<ConfirmDialog
  bind:open={confirmDelete}
  title="Delete this dictation?"
  message={pendingDelete ? `“${pendingDelete.cleaned.slice(0, 80)}${pendingDelete.cleaned.length > 80 ? "…" : ""}”` : ""}
  confirmLabel="Delete"
  danger
  onconfirm={() => pendingDelete && remove(pendingDelete)} />

<style>
  .search {
    position: relative;
    color: var(--text-3);
  }
  .search :global(svg) {
    position: absolute;
    left: 11px;
    top: 50%;
    transform: translateY(-50%);
  }
  .search input {
    padding-left: 34px;
    min-height: 38px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .summary {
    font: inherit;
    color: inherit;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    background: none;
    border: none;
    text-align: left;
    cursor: pointer;
  }
  .summary:hover {
    background: var(--surface-2);
  }
  .summary:focus-visible {
    box-shadow: inset var(--focus);
  }
  .time {
    color: var(--text-3);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    width: 62px;
    flex: 0 0 auto;
  }
  .app {
    width: 96px;
    flex: 0 0 auto;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--text-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .preview {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chev {
    color: var(--text-3);
    transition: transform 0.15s;
  }
  .open .chev {
    transform: rotate(90deg);
  }
  .open .summary {
    background: var(--surface-2);
  }
  .detail {
    padding: 4px 14px 14px;
    background: var(--surface-2);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .compare {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .compare > div {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 10px 12px;
    min-width: 0;
  }
  .lbl {
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-3);
    margin-bottom: 4px;
  }
  .raw {
    color: var(--text-2);
    font-style: italic;
  }
  .cleaned,
  .raw {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .more {
    align-self: center;
  }
</style>
