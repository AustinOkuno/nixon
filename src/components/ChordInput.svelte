<script lang="ts">
  import { api } from "../lib/api";
  import { ChordRecorder } from "../lib/chord";
  import Keys from "./Keys.svelte";

  let { value = $bindable(""), label }: { value?: string; label: string } = $props();

  let recording = $state(false);
  let preview = $state("");
  const recorder = new ChordRecorder();

  function start() {
    recorder.reset();
    preview = "";
    recording = true;
    void api.setHotkeyCapture(true).catch(() => {});
  }

  function stop() {
    if (recording) void api.setHotkeyCapture(false).catch(() => {});
    recording = false;
    recorder.reset();
  }

  function keydown(e: KeyboardEvent) {
    if (!recording) {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        start();
      }
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape" && preview === "") return stop();
    if (!e.repeat) preview = recorder.down(e);
  }

  function keyup(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    const chord = recorder.up(e);
    if (chord) {
      value = chord;
      stop();
    }
  }
</script>

<button
  type="button"
  class="chord"
  class:recording
  aria-label="{label}: {value || 'not set'}. {recording ? 'Press the new keys, Escape to cancel' : 'Activate to change'}"
  onclick={() => (recording ? stop() : start())}
  onkeydown={keydown}
  onkeyup={keyup}
  onblur={stop}>
  {#if recording}
    {#if preview}<Keys chord={preview} />{:else}<span class="hint">Press keys…</span>{/if}
  {:else if value}
    <Keys chord={value} />
  {:else}
    <span class="hint">Not set</span>
  {/if}
</button>

<style>
  .chord {
    font: inherit;
    min-width: 150px;
    min-height: 34px;
    padding: 4px 10px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--text);
    cursor: pointer;
  }
  .chord:hover {
    border-color: var(--text-3);
  }
  .recording {
    border-color: var(--accent);
    box-shadow: var(--focus);
    background: var(--accent-soft);
  }
  .hint {
    color: var(--text-3);
    font-size: 13px;
  }
  .recording .hint {
    color: var(--accent-text);
  }
</style>
