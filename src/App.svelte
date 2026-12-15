<script lang="ts">
  import { onMount } from "svelte";
  import Icon, { type IconName } from "./components/Icon.svelte";
  import Toasts from "./components/Toasts.svelte";
  import { errorText } from "./lib/api";
  import { router, type Route } from "./lib/router.svelte";
  import { store } from "./lib/settings.svelte";
  import Dictionary from "./routes/Dictionary.svelte";
  import History from "./routes/History.svelte";
  import Home from "./routes/Home.svelte";
  import Onboarding from "./routes/Onboarding.svelte";
  import SettingsPage from "./routes/Settings.svelte";
  import Snippets from "./routes/Snippets.svelte";
  import Styles from "./routes/Styles.svelte";
  import type { Settings } from "./lib/types";

  const NAV: { route: Route; label: string; icon: IconName }[] = [
    { route: "home", label: "Home", icon: "home" },
    { route: "history", label: "History", icon: "history" },
    { route: "dictionary", label: "Dictionary", icon: "book" },
    { route: "snippets", label: "Snippets", icon: "zap" },
    { route: "styles", label: "Styles", icon: "palette" },
    { route: "settings", label: "Settings", icon: "settings" },
  ];

  let loadError = $state("");
  let main: HTMLElement | undefined = $state();

  onMount(() => {
    store
      .load()
      .then(() => {
        if (!store.value!.onboarded) router.go("onboarding");
      })
      .catch((e) => (loadError = errorText(e)));
    return store.watchBackend();
  });

  // Auto-save: any change to the settings tree is saved after a short pause.
  $effect(() => {
    if (store.value) store.changed($state.snapshot(store.value) as Settings);
  });

  // Start each page at the top.
  $effect(() => {
    void router.current;
    main?.scrollTo(0, 0);
  });
</script>

{#if router.current === "onboarding" && store.value}
  <main class="onboarding" bind:this={main}>
    <Onboarding />
  </main>
{:else}
  <div class="shell">
    <nav class="sidebar" aria-label="Main">
      <div class="brand">
        <span class="logo" aria-hidden="true"><Icon name="mic" size={15} /></span>
        <span>Nixon</span>
      </div>
      <ul>
        {#each NAV as item (item.route)}
          <li>
            <a
              href="#/{item.route}"
              class:active={router.current === item.route}
              aria-current={router.current === item.route ? "page" : undefined}>
              <Icon name={item.icon} size={17} />
              {item.label}
            </a>
          </li>
        {/each}
      </ul>
      <div class="foot">
        {#if store.status === "saving"}
          <span class="save faint">Saving…</span>
        {:else if store.status === "saved"}
          <span class="save ok"><Icon name="check" size={13} /> Saved</span>
        {:else if store.status === "error"}
          <span class="save err" title={store.error}><Icon name="alert" size={13} /> Not saved</span>
        {/if}
      </div>
    </nav>
    <main class="content" bind:this={main}>
      {#if loadError}
        <div class="page"><div class="notice danger" role="alert">Could not load settings: {loadError}</div></div>
      {:else if !store.value}
        <div class="page" aria-busy="true"></div>
      {:else if router.current === "home"}
        <Home />
      {:else if router.current === "history"}
        <History />
      {:else if router.current === "dictionary"}
        <Dictionary />
      {:else if router.current === "snippets"}
        <Snippets />
      {:else if router.current === "styles"}
        <Styles />
      {:else if router.current === "settings"}
        <SettingsPage />
      {/if}
    </main>
  </div>
{/if}
<Toasts />

<style>
  .shell {
    display: grid;
    grid-template-columns: 208px 1fr;
    height: 100vh;
  }
  .sidebar {
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    padding: 16px 10px;
    gap: 14px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    font-weight: 650;
    font-size: 15px;
    padding: 2px 8px 6px;
  }
  .logo {
    width: 26px;
    height: 26px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    color: #fff;
    background: linear-gradient(140deg, var(--accent), color-mix(in srgb, var(--accent) 60%, #e0559b));
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  a {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    color: var(--text-2);
    text-decoration: none;
    font-weight: 500;
  }
  a:hover {
    background: color-mix(in srgb, var(--text) 6%, transparent);
    color: var(--text);
  }
  a.active {
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }
  a.active :global(svg) {
    color: var(--accent);
  }
  .foot {
    margin-top: auto;
    padding: 0 10px;
    min-height: 20px;
    font-size: 12.5px;
  }
  .save {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .save.ok {
    color: var(--ok);
  }
  .save.err {
    color: var(--danger);
  }
  .content,
  .onboarding {
    overflow-y: auto;
    height: 100vh;
  }
</style>
