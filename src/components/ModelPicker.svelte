<script lang="ts">
  import { api, errorText, subscribe } from "../lib/api";
  import { LOCAL_MODELS, modelFile, modelName } from "../lib/defaults";
  import { formatBytes } from "../lib/format";
  import { store } from "../lib/settings.svelte";
  import type { ModelProgress } from "../lib/types";
  import Icon from "./Icon.svelte";

  let { ondownloaded }: { ondownloaded?: () => void } = $props();

  let present = $state<boolean | null>(null);
  let progress = $state<ModelProgress | null>(null);
  let downloading = $state(false);
  let error = $state("");

  const stt = $derived(store.value!.stt);
  const selected = $derived(modelName(stt.local_model));
  const info = $derived(LOCAL_MODELS.find((m) => m.name === selected));
  const pct = $derived(progress?.total ? (progress.downloaded / progress.total) * 100 : 0);

  async function refresh() {
    try {
      await store.flush();
      const check = await api.systemCheck();
      present = check.model.name === stt.local_model ? check.model.present : null;
    } catch {
      present = null;
    }
  }

  $effect(() => {
    void stt.local_model;
    void refresh();
  });

  $effect(() =>
    subscribe("model-progress", (p) => {
      if (modelName(p.name) === selected) progress = p;
    }),
  );

  async function download() {
    const file = stt.local_model;
    downloading = true;
    error = "";
    progress = null;
    try {
      await api.downloadModel(file);
      await refresh();
      ondownloaded?.();
    } catch (e) {
      error = errorText(e);
    } finally {
      downloading = false;
    }
  }
</script>

<div class="picker">
  <div class="row">
    <label class="sr-only" for="model-select">Local speech model</label>
    <select
      id="model-select"
      value={selected}
      disabled={downloading}
      onchange={(e) => (stt.local_model = modelFile(e.currentTarget.value))}>
      {#each LOCAL_MODELS as m (m.name)}
        <option value={m.name}>{m.label} · {m.size}</option>
      {/each}
      {#if !info}<option value={selected}>{stt.local_model}</option>{/if}
    </select>
    {#if present}
      <span class="badge ok"><Icon name="check" size={12} /> Installed</span>
    {:else}
      <button class="btn primary" type="button" onclick={download} disabled={downloading}>
        <Icon name="download" size={15} />
        {downloading ? "Downloading…" : "Download"}
      </button>
    {/if}
  </div>
  {#if info}<p class="small muted">{info.note}. File: <code>{stt.local_model}</code></p>{/if}
  {#if downloading}
    <div
      class="progress"
      role="progressbar"
      aria-label="Model download"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(pct)}>
      <div style:width="{pct}%"></div>
    </div>
    <p class="small faint">
      {#if progress?.total}{formatBytes(progress.downloaded)} of {formatBytes(progress.total)} · {Math.round(pct)}%{:else if progress}{formatBytes(progress.downloaded)}{:else}Starting…{/if}
    </p>
  {/if}
  {#if error}<p class="small err" role="alert">{error}</p>{/if}
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }
  select {
    flex: 1;
  }
  .err {
    color: var(--danger);
  }
</style>
