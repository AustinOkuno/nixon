<script lang="ts">
  import Icon, { type IconName } from "../components/Icon.svelte";
  import Keys from "../components/Keys.svelte";
  import { api, subscribe } from "../lib/api";
  import { formatCompact, formatMinutes, relativeTime } from "../lib/format";
  import { store } from "../lib/settings.svelte";
  import type { HistoryEntry, Stats } from "../lib/types";

  let stats = $state<Stats | null>(null);
  let recent = $state<HistoryEntry[]>([]);
  let now = $state(Date.now());

  async function load() {
    [stats, recent] = await Promise.all([api.getStats(), api.listHistory("", 5, 0)]);
    now = Date.now();
  }

  $effect(() => {
    void load();
    return subscribe("history-changed", () => void load());
  });

  const tiles = $derived<{ label: string; value: string; sub?: string; icon: IconName }[]>(
    stats
      ? [
          { label: "Words dictated", value: formatCompact(stats.total_words), sub: `${formatCompact(stats.total_dictations)} dictations`, icon: "type" },
          { label: "Average speed", value: `${Math.round(stats.avg_wpm)}`, sub: "words per minute", icon: "gauge" },
          { label: "Time saved", value: formatMinutes(stats.time_saved_minutes), sub: "vs. typing at 40 wpm", icon: "clock" },
          { label: "Words today", value: formatCompact(stats.words_today), icon: "today" },
          { label: "Current streak", value: `${stats.current_streak_days} ${stats.current_streak_days === 1 ? "day" : "days"}`, icon: "flame" },
          { label: "Longest streak", value: `${stats.longest_streak_days} ${stats.longest_streak_days === 1 ? "day" : "days"}`, icon: "trophy" },
        ]
      : [],
  );
</script>

<div class="page">
  <header class="page-header">
    <div>
      <h1>Welcome back</h1>
      <p>
        Hold <Keys chord={store.value!.hotkey} /> anywhere and speak. Double-tap for hands-free.
      </p>
    </div>
  </header>

  <section class="tiles" aria-label="Stats">
    {#each tiles as t (t.label)}
      <div class="card tile">
        <div class="tile-label"><Icon name={t.icon} size={14} /> {t.label}</div>
        <div class="tile-value">{t.value}</div>
        {#if t.sub}<div class="tile-sub">{t.sub}</div>{/if}
      </div>
    {/each}
  </section>

  <div class="row between">
    <h2>Recent dictations</h2>
    <a class="btn ghost sm" href="#/history">View all <Icon name="chevron" size={14} /></a>
  </div>
  <section class="card">
    {#each recent as h (h.id)}
      <div class="recent">
        <div class="meta">
          <span class="app">{h.app}</span>
          <span class="faint small">{relativeTime(h.created_at, now)}</span>
        </div>
        <p class="text">{h.cleaned.replace(/\s+/g, " ")}</p>
      </div>
    {:else}
      <div class="empty">
        <strong>No dictations yet</strong>
        Hold <Keys chord={store.value!.hotkey} />, say something, and let go.
      </div>
    {/each}
  </section>
</div>

<style>
  .page-header p {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 12px;
  }
  .tile {
    padding: 14px 16px;
  }
  .tile-label {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-2);
    font-size: 12.5px;
    font-weight: 500;
  }
  .tile-label :global(svg) {
    color: var(--accent);
  }
  .tile-value {
    font-size: 26px;
    font-weight: 650;
    letter-spacing: -0.02em;
    margin-top: 6px;
    font-variant-numeric: tabular-nums;
  }
  .tile-sub {
    color: var(--text-3);
    font-size: 12px;
  }
  .between {
    justify-content: space-between;
    margin-bottom: -8px;
  }
  .recent {
    padding: 12px 16px;
  }
  .recent + .recent {
    border-top: 1px solid var(--border);
  }
  .meta {
    display: flex;
    gap: 8px;
    align-items: baseline;
  }
  .app {
    font-weight: 500;
    font-size: 12.5px;
    color: var(--text-2);
  }
  .text {
    margin-top: 2px;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  @media (max-width: 720px) {
    .tiles {
      grid-template-columns: repeat(2, 1fr);
    }
  }
</style>
