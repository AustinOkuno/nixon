<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import { store } from "../lib/settings.svelte";
  import { CATEGORY_LABELS, STYLE_CATEGORIES, TONES, TONE_HINTS, TONE_LABELS, toneExample } from "../lib/tones";
  import type { AppCategory, Tone } from "../lib/types";

  const s = $derived(store.value!);
  const categories = Object.keys(CATEGORY_LABELS) as AppCategory[];

  function addOverride() {
    s.app_overrides.push({ matcher: "", category: "work-message", tone: null, disabled: false });
  }
</script>

<div class="page">
  <header class="page-header">
    <div>
      <h1>Styles</h1>
      <p>Pick how your words should sound in each kind of app. Code, AI chats and documents stay formal.</p>
    </div>
  </header>

  {#each STYLE_CATEGORIES as cat (cat.key)}
    <section class="card card-pad cat" aria-labelledby="style-{cat.key}">
      <div class="cat-head">
        <h2 id="style-{cat.key}">{cat.label}</h2>
        <span class="faint small">{cat.hint}</span>
      </div>
      <div class="tones" role="radiogroup" aria-labelledby="style-{cat.key}">
        {#each TONES as tone (tone)}
          {@const checked = s.styles[cat.key] === tone}
          <label class="tone" class:checked>
            <input
              type="radio"
              class="sr-only"
              name="tone-{cat.key}"
              value={tone}
              {checked}
              onchange={() => (s.styles[cat.key] = tone)} />
            <span class="tone-name">
              {TONE_LABELS[tone]}
              {#if checked}<span class="tick"><Icon name="check" size={13} /></span>{/if}
            </span>
            <span class="tone-hint">{TONE_HINTS[tone]}</span>
            <span class="example">{toneExample(cat.key, tone).replace(/\n+/g, "\n")}</span>
          </label>
        {/each}
      </div>
    </section>
  {/each}

  <div class="page-header overrides-head">
    <div>
      <h2>Per-app overrides</h2>
      <p class="small">Match an app by process name or window title (case-insensitive). The first match wins.</p>
    </div>
    <button class="btn" type="button" onclick={addOverride}><Icon name="plus" size={15} /> Add app</button>
  </div>

  {#if s.app_overrides.length === 0}
    <div class="card empty small">
      <strong>No overrides</strong>
      Nixon detects most apps on its own. Add one to force a category or tone, or to turn dictation cleanup off in an app.
    </div>
  {:else}
    <div class="card table-wrap">
      <table>
        <thead>
          <tr>
            <th scope="col">App matches</th>
            <th scope="col">Treat as</th>
            <th scope="col">Tone</th>
            <th scope="col" class="center">Disabled</th>
            <th scope="col"><span class="sr-only">Remove</span></th>
          </tr>
        </thead>
        <tbody>
          {#each s.app_overrides as o, i (i)}
            <tr>
              <td>
                <input type="text" bind:value={o.matcher} placeholder="e.g. slack" aria-label="App matcher {i + 1}" />
              </td>
              <td>
                <select bind:value={o.category} aria-label="Category for {o.matcher || `row ${i + 1}`}">
                  {#each categories as c (c)}<option value={c}>{CATEGORY_LABELS[c]}</option>{/each}
                </select>
              </td>
              <td>
                <select
                  value={o.tone ?? ""}
                  onchange={(e) => (o.tone = (e.currentTarget.value || null) as Tone | null)}
                  aria-label="Tone for {o.matcher || `row ${i + 1}`}">
                  <option value="">Category default</option>
                  {#each TONES as t (t)}<option value={t}>{TONE_LABELS[t]}</option>{/each}
                </select>
              </td>
              <td class="center">
                <input
                  type="checkbox"
                  bind:checked={o.disabled}
                  aria-label="Disable Nixon in {o.matcher || `row ${i + 1}`}" />
              </td>
              <td>
                <button
                  class="btn ghost icon"
                  type="button"
                  aria-label="Remove {o.matcher || `row ${i + 1}`}"
                  onclick={() => s.app_overrides.splice(i, 1)}><Icon name="trash" size={15} /></button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .cat {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .cat-head {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  .tones {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }
  .tone {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition: border-color 0.12s, background 0.12s;
  }
  .tone:hover {
    border-color: var(--border-strong);
  }
  .tone.checked {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .tone:has(:focus-visible) {
    box-shadow: var(--focus);
  }
  .tone-name {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-weight: 600;
  }
  .tick {
    color: var(--accent-text);
  }
  .tone-hint {
    font-size: 11.5px;
    color: var(--text-3);
  }
  .example {
    margin-top: 6px;
    font-size: 12.5px;
    color: var(--text-2);
    white-space: pre-line;
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .overrides-head {
    margin-top: 8px;
    align-items: center;
  }
  .table-wrap {
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    text-align: left;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-3);
    padding: 10px 8px 6px;
  }
  th:first-child,
  td:first-child {
    padding-left: 14px;
  }
  td {
    padding: 6px 8px;
    border-top: 1px solid var(--border);
  }
  td:last-child {
    width: 44px;
    padding-right: 8px;
  }
  .center {
    text-align: center;
    width: 80px;
  }
</style>
