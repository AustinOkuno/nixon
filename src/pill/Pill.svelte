<script lang="ts">
  import { onMount } from "svelte";
  import { api, subscribe } from "../lib/api";
  import { formatDuration } from "../lib/format";
  import type { PillState } from "../lib/types";
  import { LevelHistory } from "../lib/waveform";
  import { playCue } from "./sounds";
  import { modeLabel, soundFor } from "./transitions";

  const BARS = 22;
  const levels = new LevelHistory(BARS);

  let pill = $state<PillState>({ state: "idle" });
  let bars = $state<readonly number[]>(levels.bars().slice());
  let sounds = true;
  let startedAt = $state(0);
  let now = $state(Date.now());

  const label = $derived(modeLabel(pill.mode));
  const handsFree = $derived(pill.mode === "hands-free");

  function loadSettings() {
    api
      .getSettings()
      .then((s) => (sounds = s.sounds))
      .catch(() => undefined);
  }

  function setState(next: PillState) {
    const cue = soundFor(pill.state, next.state);
    if (next.state === "recording" && pill.state !== "recording") {
      levels.reset();
      bars = levels.bars().slice();
      startedAt = Date.now();
      now = startedAt;
    }
    pill = next;
    if (cue && sounds) playCue(cue);
  }

  onMount(() => {
    loadSettings();
    const offs = [
      subscribe("pill-state", setState),
      subscribe("audio-level", (l) => {
        if (pill.state !== "recording") return;
        levels.push(l);
        bars = levels.bars().slice();
      }),
      subscribe("settings-changed", (s) => (s ? (sounds = s.sounds) : loadSettings())),
    ];
    const tick = setInterval(() => {
      if (pill.state === "recording" && handsFree) now = Date.now();
    }, 250);
    return () => {
      offs.forEach((off) => off());
      clearInterval(tick);
    };
  });
</script>

<div class="stage">
  <div
    class="capsule {pill.state}"
    class:command={pill.mode === "command"}
    role="status"
    aria-live="polite"
    aria-hidden={pill.state === "idle"}>
    {#if pill.state === "recording"}
      <span class="rec" aria-hidden="true"></span>
      <span class="wave" aria-hidden="true">
        {#each bars as h, i (i)}<span style:transform="scaleY({h})"></span>{/each}
      </span>
      {#if label}
        <span class="mode">{handsFree ? formatDuration(now - startedAt) : label}</span>
      {/if}
      <span class="sr-only">Recording{label ? `, ${label}` : ""}</span>
    {:else if pill.state === "processing"}
      <span class="dots" aria-hidden="true"><span></span><span></span><span></span></span>
      <span class="sr-only">Processing</span>
    {:else if pill.state === "error"}
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"
        stroke-linecap="round" aria-hidden="true"><path d="M12 8v5M12 16.5h.01" /><circle cx="12" cy="12" r="10" /></svg>
      <span class="msg" title={pill.message ?? ""}>{pill.message || "Something went wrong"}</span>
    {/if}
  </div>
</div>

<style>
  :global(html),
  :global(body) {
    background: transparent !important;
    font-family: system-ui, -apple-system, "Segoe UI", Ubuntu, Cantarell, "Noto Sans", sans-serif;
    user-select: none;
    cursor: default;
  }
  .stage {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
  }
  .capsule {
    --h: 44px;
    box-sizing: border-box;
    position: relative;
    width: 200px;
    height: var(--h);
    border-radius: calc(var(--h) / 2);
    padding: 0 16px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: #f2f2f5;
    background: rgb(22 22 28 / 0.92);
    border: 1px solid rgb(255 255 255 / 0.1);
    box-shadow:
      0 2px 6px rgb(0 0 0 / 0.3),
      inset 0 1px 0 rgb(255 255 255 / 0.06);
    overflow: hidden;
    transition:
      opacity 0.16s ease,
      transform 0.16s ease;
  }
  .capsule.idle {
    opacity: 0;
    transform: scale(0.9);
  }
  .rec {
    width: 8px;
    height: 8px;
    flex: 0 0 auto;
    border-radius: 50%;
    background: #ff4d4f;
    box-shadow: 0 0 0 3px rgb(255 77 79 / 0.22);
    animation: pulse 1.4s ease-in-out infinite;
  }
  .command .rec {
    background: #8f8af7;
    box-shadow: 0 0 0 3px rgb(143 138 247 / 0.25);
  }
  @keyframes pulse {
    50% {
      opacity: 0.55;
    }
  }
  .wave {
    flex: 1;
    height: 22px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 2px;
    min-width: 0;
  }
  .wave span {
    width: 3px;
    height: 100%;
    border-radius: 2px;
    background: currentColor;
    transform-origin: center;
    transition: transform 0.07s linear;
  }
  .mode {
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: rgb(255 255 255 / 0.7);
    font-variant-numeric: tabular-nums;
    flex: 0 0 auto;
  }
  .processing::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(
      100deg,
      transparent 20%,
      rgb(255 255 255 / 0.1) 45%,
      rgb(160 150 255 / 0.16) 50%,
      transparent 75%
    );
    transform: translateX(-100%);
    animation: shimmer 1.3s ease-in-out infinite;
  }
  @keyframes shimmer {
    to {
      transform: translateX(100%);
    }
  }
  .dots {
    display: flex;
    gap: 6px;
  }
  .dots span {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: rgb(255 255 255 / 0.75);
    animation: bounce 1s ease-in-out infinite;
  }
  .dots span:nth-child(2) {
    animation-delay: 0.15s;
  }
  .dots span:nth-child(3) {
    animation-delay: 0.3s;
  }
  @keyframes bounce {
    0%,
    80%,
    100% {
      opacity: 0.35;
      transform: translateY(0);
    }
    40% {
      opacity: 1;
      transform: translateY(-3px);
    }
  }
  .error {
    color: #ffb4b4;
    justify-content: flex-start;
  }
  .error svg {
    flex: 0 0 auto;
  }
  .msg {
    font-size: 12.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: #f2f2f5;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: -1px;
    padding: 0;
    border: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @media (prefers-reduced-motion: reduce) {
    .rec,
    .dots span,
    .processing::after {
      animation: none;
    }
  }
</style>
