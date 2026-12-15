<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import Keys from "../components/Keys.svelte";
  import ModelPicker from "../components/ModelPicker.svelte";
  import { api, errorText, subscribe } from "../lib/api";
  import { router } from "../lib/router.svelte";
  import { store } from "../lib/settings.svelte";
  import type { DictationResult, SystemCheck } from "../lib/types";

  const STEPS = ["Welcome", "System check", "Speech model", "AI cleanup", "Practice", "Done"] as const;
  const s = $derived(store.value!);

  let step = $state(0);
  let check = $state<SystemCheck | null>(null);
  let checking = $state(false);
  let checkError = $state("");
  let testing = $state(false);
  let testResult = $state<{ ok: boolean; text: string } | null>(null);
  let practiceText = $state("");
  let result = $state<DictationResult | null>(null);
  let heading: HTMLHeadingElement | undefined = $state();

  const PHRASE = "Um, so let's meet at two, actually three p.m. on Thursday, and I'll bring the slides.";

  async function runCheck() {
    checking = true;
    checkError = "";
    try {
      await store.flush();
      check = await api.systemCheck();
    } catch (e) {
      checkError = errorText(e);
    } finally {
      checking = false;
    }
  }

  async function testLlm() {
    testing = true;
    testResult = null;
    try {
      await store.flush();
      testResult = { ok: true, text: await api.testLlm() };
    } catch (e) {
      testResult = { ok: false, text: errorText(e) };
    } finally {
      testing = false;
    }
  }

  $effect(() => {
    if ((step === 1 || step === 3) && !check && !checking) void runCheck();
  });

  $effect(() => subscribe("dictation-result", (r) => (result = r)));

  function go(to: number) {
    step = to;
    queueMicrotask(() => heading?.focus());
  }

  async function finish() {
    s.onboarded = true;
    await store.flush();
    router.go("home");
  }

  const isLinux = $derived(check?.os === "linux");
  const metaName = $derived(check?.os === "windows" ? "Win" : "Super");
</script>

<div class="wrap">
  <ol class="stepper" aria-label="Setup steps">
    {#each STEPS as label, i (label)}
      <li class:done={i < step} class:current={i === step} aria-current={i === step ? "step" : undefined}>
        <span class="dot">{#if i < step}<Icon name="check" size={12} />{:else}{i + 1}{/if}</span>
        <span class="step-label">{label}</span>
      </li>
    {/each}
  </ol>

  <section class="card panel" aria-labelledby="step-title">
    {#if step === 0}
      <div class="hero">
        <span class="logo" aria-hidden="true"><Icon name="mic" size={26} /></span>
        <h1 id="step-title" tabindex="-1" bind:this={heading}>Welcome to Nixon</h1>
        <p class="muted">
          Dictate into any app. Hold <Keys chord={s.hotkey} />, speak naturally, let go, and polished text
          appears where your cursor is.
        </p>
        <p class="faint small">Setup takes about two minutes.</p>
      </div>
    {:else if step === 1}
      <h1 id="step-title" tabindex="-1" bind:this={heading}>System check</h1>
      <p class="muted">Making sure Nixon can hear you and type for you.</p>
      {#if checkError}
        <div class="notice danger" role="alert"><Icon name="alert" size={15} /> {checkError}</div>
      {:else if !check}
        <p class="faint" aria-busy="true">Checking…</p>
      {:else}
        <ul class="checks">
          <li>
            <span class="status" class:ok={check.microphone_ok}><Icon name={check.microphone_ok ? "check" : "x"} size={14} /></span>
            <div>
              <div class="label">Microphone</div>
              {#if check.microphone_ok}
                <div class="desc">A microphone is connected and readable.</div>
              {:else}
                <div class="desc fix">
                  No working microphone found. Plug one in{isLinux
                    ? ", and check it appears in your sound settings (PipeWire/PulseAudio)"
                    : " and allow desktop apps to use it in Settings › Privacy & security › Microphone"}.
                </div>
              {/if}
            </div>
          </li>
          <li>
            <span class="status" class:ok={check.input_control_ok}><Icon name={check.input_control_ok ? "check" : "x"} size={14} /></span>
            <div>
              <div class="label">Global shortcut and typing</div>
              {#if check.input_control_ok}
                <div class="desc">Nixon can listen for its shortcut and paste into other apps.</div>
              {:else}
                <div class="desc fix">
                  {isLinux
                    ? "Nixon can't listen for keys or type in this session. Log in with an X11 session (\"Cinnamon\" rather than \"Cinnamon on Wayland\")."
                    : "Nixon can't listen for keys or type. Apps running as administrator only accept input from apps that also run as administrator."}
                </div>
              {/if}
            </div>
          </li>
          <li>
            <span class="status" class:ok={check.session !== "wayland"} class:warn={check.session === "wayland"}>
              <Icon name={check.session === "wayland" ? "alert" : "check"} size={14} />
            </span>
            <div>
              <div class="label">Desktop session <span class="badge">{check.session}</span></div>
              {#if check.session === "wayland"}
                <div class="desc fix">
                  Wayland doesn't let apps see global hotkeys. Log in with an X11 session, or bind a desktop
                  keyboard shortcut to <code>nixon --toggle</code> to start and stop dictation.
                </div>
              {:else}
                <div class="desc">Global hotkeys are supported.</div>
              {/if}
            </div>
          </li>
        </ul>
        {#each check.notes as note (note)}
          <div class="notice"><Icon name="info" size={15} /> {note}</div>
        {/each}
        <button class="btn sm again" type="button" onclick={runCheck} disabled={checking}>
          <Icon name="refresh" size={14} /> Check again
        </button>
      {/if}
    {:else if step === 2}
      <h1 id="step-title" tabindex="-1" bind:this={heading}>Speech model</h1>
      {#if s.stt.provider === "local"}
        <p class="muted">
          Nixon turns speech into text on your computer with whisper.cpp. Base is a good start; pick a
          larger model later in Settings if you want more accuracy.
        </p>
        <ModelPicker />
      {:else}
        <p class="muted">You're using a cloud transcription API. You can change this in Settings.</p>
      {/if}
    {:else if step === 3}
      <h1 id="step-title" tabindex="-1" bind:this={heading}>AI cleanup with Claude</h1>
      <p class="muted">
        Nixon removes filler words, fixes punctuation and applies your corrections using the Claude Code CLI
        on your own subscription.
      </p>
      {#if check}
        <ul class="checks">
          <li>
            <span class="status" class:ok={check.claude_cli.found}><Icon name={check.claude_cli.found ? "check" : "x"} size={14} /></span>
            <div>
              <div class="label">Claude Code CLI</div>
              {#if check.claude_cli.found}
                <div class="desc">Found{check.claude_cli.version ? ` · ${check.claude_cli.version}` : ""}</div>
              {:else}
                <div class="desc fix">
                  Not found. Install it with <code>npm install -g @anthropic-ai/claude-code</code>, run
                  <code>claude</code> once to sign in, then check again. Or use rules-only cleanup for now.
                </div>
              {/if}
            </div>
          </li>
        </ul>
      {/if}
      <div class="row">
        <button class="btn" type="button" onclick={testLlm} disabled={testing}>
          <Icon name="play" size={14} /> {testing ? "Testing…" : "Test cleanup"}
        </button>
        {#if check && !check.claude_cli.found}
          <button class="btn" type="button" onclick={runCheck} disabled={checking}><Icon name="refresh" size={14} /> Check again</button>
          <button class="btn ghost" type="button" onclick={() => (s.llm.provider = "rules-only")} disabled={s.llm.provider === "rules-only"}>
            {s.llm.provider === "rules-only" ? "Using rules only" : "Use rules only"}
          </button>
        {/if}
      </div>
      {#if testResult}
        <div class="notice {testResult.ok ? '' : 'danger'}" role="status">
          <Icon name={testResult.ok ? "check" : "alert"} size={15} />
          <span>{testResult.text}</span>
        </div>
      {/if}
    {:else if step === 4}
      <h1 id="step-title" tabindex="-1" bind:this={heading}>Try it</h1>
      <p class="muted">
        Click in the box, hold <Keys chord={s.hotkey} /> and say:
      </p>
      <blockquote>“{PHRASE}”</blockquote>
      <label class="sr-only" for="practice">Practice area</label>
      <textarea id="practice" rows="3" bind:value={practiceText} placeholder="Your text appears here…"></textarea>
      {#if result}
        {#if result.error}
          <div class="notice danger" role="alert"><Icon name="alert" size={15} /> {result.error}</div>
        {:else}
          <div class="compare" aria-live="polite">
            <div>
              <div class="lbl">What you said</div>
              <p class="raw">{result.raw}</p>
            </div>
            <div>
              <div class="lbl">Cleaned {result.used_llm ? "by AI" : "by rules"}</div>
              <p>{result.text}</p>
            </div>
          </div>
          <div class="timings small">
            <span>Speech {result.timings.stt_ms} ms</span>
            <span>Cleanup {result.timings.llm_ms} ms</span>
            <span class:slow={result.timings.total_ms > 1000}>Total {result.timings.total_ms} ms</span>
            {#if result.llm_note}<span class="faint">· {result.llm_note}</span>{/if}
          </div>
        {/if}
      {:else}
        <p class="faint small">
          Tip: on {metaName === "Win" ? "Windows" : "Linux"}, <kbd>Ctrl</kbd> + <kbd>{metaName}</kbd> means the
          Ctrl key and the {metaName === "Win" ? "Windows" : "Super (Windows logo)"} key together.
        </p>
      {/if}
    {:else}
      <div class="hero">
        <span class="logo ok" aria-hidden="true"><Icon name="check" size={26} /></span>
        <h1 id="step-title" tabindex="-1" bind:this={heading}>You're all set</h1>
        <ul class="recap muted">
          <li>Hold <Keys chord={s.hotkey} /> to dictate, double-tap for hands-free.</li>
          <li>Select text and hold <Keys chord={s.command_hotkey} /> to edit it with your voice.</li>
          <li>Nixon lives in the tray. Open this window from there any time.</li>
        </ul>
      </div>
    {/if}
  </section>

  <div class="nav">
    {#if step > 0}
      <button class="btn ghost" type="button" onclick={() => go(step - 1)}>Back</button>
    {/if}
    <span class="grow"></span>
    {#if step === 0}
      <button class="btn primary" type="button" onclick={() => go(1)}>Get started <Icon name="arrowRight" size={15} /></button>
    {:else if step < STEPS.length - 1}
      {#if step === 4 && !result}
        <button class="btn ghost" type="button" onclick={() => go(step + 1)}>Skip</button>
      {/if}
      <button class="btn primary" type="button" onclick={() => go(step + 1)}>Continue</button>
    {:else}
      <button class="btn primary" type="button" onclick={finish}>Start using Nixon</button>
    {/if}
  </div>
</div>

<style>
  .wrap {
    max-width: 640px;
    margin: 0 auto;
    padding: 32px 24px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .stepper {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    gap: 4px;
  }
  .stepper li {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    position: relative;
    font-size: 11.5px;
    color: var(--text-3);
    text-align: center;
  }
  .stepper li:not(:first-child)::before {
    content: "";
    position: absolute;
    top: 11px;
    right: calc(50% + 16px);
    width: calc(100% - 28px);
    height: 2px;
    border-radius: 1px;
    background: var(--border);
  }
  .stepper li.done::before,
  .stepper li.current::before {
    background: var(--accent);
  }
  .dot {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-weight: 600;
    font-size: 12px;
    border: 2px solid var(--border-strong);
    background: var(--surface);
  }
  .current {
    color: var(--text) !important;
    font-weight: 500;
  }
  .current .dot {
    border-color: var(--accent);
    color: var(--accent-text);
  }
  .done .dot {
    background: var(--accent);
    border-color: var(--accent);
    color: #fff;
  }
  .panel {
    padding: 28px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 340px;
  }
  h1:focus {
    outline: none;
  }
  .hero {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 12px;
    margin: auto 0;
  }
  .hero p {
    max-width: 440px;
  }
  .logo {
    width: 56px;
    height: 56px;
    border-radius: 16px;
    display: grid;
    place-items: center;
    color: #fff;
    background: linear-gradient(140deg, var(--accent), color-mix(in srgb, var(--accent) 60%, #e0559b));
    box-shadow: 0 8px 24px color-mix(in srgb, var(--accent) 35%, transparent);
  }
  .logo.ok {
    background: var(--ok);
    box-shadow: 0 8px 24px color-mix(in srgb, var(--ok) 30%, transparent);
  }
  .checks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }
  .checks li {
    display: flex;
    gap: 12px;
    padding: 12px 14px;
  }
  .checks li + li {
    border-top: 1px solid var(--border);
  }
  .status {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    background: var(--danger-soft);
    color: var(--danger);
  }
  .status.ok {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .status.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .label {
    font-weight: 500;
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .desc {
    color: var(--text-2);
    font-size: 13px;
  }
  .fix {
    color: var(--text);
  }
  .again {
    align-self: flex-start;
  }
  .notice span {
    white-space: pre-wrap;
  }
  blockquote {
    margin: 0;
    padding: 10px 14px;
    border-left: 3px solid var(--accent);
    background: var(--accent-soft);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    font-style: italic;
  }
  .muted :global(.keys) {
    vertical-align: middle;
  }
  .compare {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .compare > div {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 10px 12px;
    background: var(--surface-2);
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
  .timings {
    display: flex;
    gap: 14px;
    flex-wrap: wrap;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  .slow {
    color: var(--warn);
  }
  .recap {
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-left: 18px;
    margin: 4px 0 0;
  }
  .nav {
    display: flex;
    gap: 8px;
  }
</style>
