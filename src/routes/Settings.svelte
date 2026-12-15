<script lang="ts">
  import ChordInput from "../components/ChordInput.svelte";
  import Icon from "../components/Icon.svelte";
  import ModelPicker from "../components/ModelPicker.svelte";
  import Segmented from "../components/Segmented.svelte";
  import Toggle from "../components/Toggle.svelte";
  import { api, errorText } from "../lib/api";
  import { LANGUAGES } from "../lib/defaults";
  import { store } from "../lib/settings.svelte";
  import type { LlmProvider, PillPosition, SttProvider } from "../lib/types";

  const s = $derived(store.value!);

  let mics = $state<string[]>([]);
  let testing = $state(false);
  let testResult = $state<{ ok: boolean; text: string } | null>(null);

  $effect(() => {
    api
      .listMicrophones()
      .then((m) => (mics = m))
      .catch(() => (mics = []));
  });

  const PILL_POSITIONS: { value: PillPosition; label: string }[] = [
    { value: "bottom-center", label: "Bottom center" },
    { value: "top-center", label: "Top center" },
    { value: "bottom-left", label: "Bottom left" },
    { value: "bottom-right", label: "Bottom right" },
  ];
  const STT: { value: SttProvider; label: string }[] = [
    { value: "local", label: "On this computer" },
    { value: "cloud", label: "Cloud API" },
  ];
  const LLM: { value: LlmProvider; label: string }[] = [
    { value: "claude-cli", label: "Claude Code" },
    { value: "open-ai-compatible", label: "OpenAI-compatible" },
    { value: "rules-only", label: "Rules only" },
  ];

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

  const localOnlyConflict = $derived(
    s.privacy.local_only && (s.stt.provider === "cloud" || s.llm.provider === "claude-cli"),
  );
</script>

{#snippet toggle(label: string, desc: string, get: () => boolean, set: (v: boolean) => void)}
  <div class="setting">
    <div class="text">
      <div class="label">{label}</div>
      <div class="desc">{desc}</div>
    </div>
    <Toggle {label} bind:checked={get, set} />
  </div>
{/snippet}

<div class="page">
  <header class="page-header">
    <div>
      <h1>Settings</h1>
      <p>Changes are saved automatically.</p>
    </div>
  </header>

  <h2 class="section-title">Shortcuts</h2>
  <section class="card">
    <div class="setting">
      <div class="text">
        <div class="label">Dictation</div>
        <div class="desc">Hold to talk. Double-tap to go hands-free, tap again to stop.</div>
      </div>
      <ChordInput label="Dictation shortcut" bind:value={s.hotkey} />
    </div>
    <div class="setting">
      <div class="text">
        <div class="label">Command mode</div>
        <div class="desc">Select text, hold, and say how to change it. Or ask a quick question.</div>
      </div>
      <ChordInput label="Command shortcut" bind:value={s.command_hotkey} />
    </div>
    <div class="setting">
      <div class="text">
        <label class="label" for="double-tap">Double-tap window</label>
        <div class="desc">Max time between two taps that starts hands-free mode.</div>
      </div>
      <div class="control">
        <input id="double-tap" type="range" min="200" max="700" step="25" bind:value={s.double_tap_ms} />
        <span class="num">{s.double_tap_ms} ms</span>
      </div>
    </div>
  </section>

  <h2 class="section-title">Audio</h2>
  <section class="card">
    <div class="setting">
      <div class="text">
        <label class="label" for="mic">Microphone</label>
      </div>
      <div class="control">
        <select
          id="mic"
          value={s.microphone ?? ""}
          onchange={(e) => (s.microphone = e.currentTarget.value || null)}>
          <option value="">System default</option>
          {#each mics as m (m)}<option value={m}>{m}</option>{/each}
          {#if s.microphone && !mics.includes(s.microphone)}
            <option value={s.microphone}>{s.microphone} (not connected)</option>
          {/if}
        </select>
      </div>
    </div>
    {@render toggle("Sounds", "Play a soft tone when recording starts and stops.", () => s.sounds, (v) => (s.sounds = v))}
    {@render toggle("Whisper mode", "Boost quiet speech so you can dictate in a library or open office.", () => s.whisper_mode, (v) => (s.whisper_mode = v))}
  </section>

  <h2 class="section-title">General</h2>
  <section class="card">
    {@render toggle("Launch at login", "Start Nixon in the tray when you log in.", () => s.launch_at_login, (v) => (s.launch_at_login = v))}
    <div class="setting">
      <div class="text"><label class="label" for="pill-pos">Pill position</label></div>
      <div class="control">
        <select id="pill-pos" bind:value={s.pill_position}>
          {#each PILL_POSITIONS as p (p.value)}<option value={p.value}>{p.label}</option>{/each}
        </select>
      </div>
    </div>
    <div class="setting">
      <div class="text">
        <label class="label" for="lang">Language</label>
        <div class="desc">Auto-detect handles switching languages mid-sentence.</div>
      </div>
      <div class="control">
        <select id="lang" bind:value={s.language}>
          {#each LANGUAGES as l (l.code)}<option value={l.code}>{l.label}</option>{/each}
        </select>
      </div>
    </div>
  </section>

  <h2 class="section-title">Speech recognition</h2>
  <section class="card">
    <div class="setting">
      <div class="text">
        <div class="label">Transcribe</div>
        <div class="desc">
          {s.stt.provider === "local" ? "Private and offline with whisper.cpp." : "Faster on slow machines; audio is sent to the API."}
        </div>
      </div>
      <Segmented label="Speech recognition provider" options={STT} bind:value={s.stt.provider} />
    </div>
    {#if s.stt.provider === "local"}
      <div class="setting stack">
        <div class="label">Model</div>
        <ModelPicker />
      </div>
    {:else}
      <div class="setting stack">
        <div class="fields">
          <label class="field full">
            <span>Endpoint URL</span>
            <input type="url" bind:value={s.stt.cloud_url} spellcheck="false" />
          </label>
          <label class="field">
            <span>Model</span>
            <input type="text" bind:value={s.stt.cloud_model} spellcheck="false" />
          </label>
          <label class="field">
            <span>API key</span>
            <input type="password" bind:value={s.stt.cloud_api_key} placeholder="Uses NIXON_STT_API_KEY if empty" autocomplete="off" />
          </label>
        </div>
      </div>
    {/if}
  </section>

  <h2 class="section-title">AI cleanup</h2>
  <section class="card">
    <div class="setting">
      <div class="text">
        <div class="label">Clean up with</div>
        <div class="desc">
          {#if s.llm.provider === "claude-cli"}Uses the Claude Code CLI on your own subscription.
          {:else if s.llm.provider === "open-ai-compatible"}Any OpenAI-compatible chat endpoint, like a local Ollama.
          {:else}Deterministic rules only: instant and offline, less polished.{/if}
        </div>
      </div>
      <Segmented label="Cleanup provider" options={LLM} bind:value={s.llm.provider} />
    </div>
    {#if s.llm.provider !== "rules-only"}
      <div class="setting stack">
        <div class="fields">
          {#if s.llm.provider === "claude-cli"}
            <label class="field">
              <span>Claude CLI command</span>
              <input type="text" bind:value={s.llm.claude_bin} spellcheck="false" />
            </label>
            <label class="field">
              <span>Model</span>
              <input type="text" list="claude-models" bind:value={s.llm.claude_model} spellcheck="false" />
              <datalist id="claude-models">
                <option value="haiku"></option>
                <option value="sonnet"></option>
                <option value="opus"></option>
              </datalist>
            </label>
          {:else}
            <label class="field full">
              <span>Chat completions URL</span>
              <input type="url" bind:value={s.llm.openai_url} spellcheck="false" />
            </label>
            <label class="field">
              <span>Model</span>
              <input type="text" bind:value={s.llm.openai_model} spellcheck="false" />
            </label>
            <label class="field">
              <span>API key</span>
              <input type="password" bind:value={s.llm.openai_api_key} placeholder="Not needed for Ollama" autocomplete="off" />
            </label>
          {/if}
        </div>
      </div>
    {/if}
    <div class="setting">
      <div class="text">
        <label class="label" for="timeout">Timeout</label>
        <div class="desc">If the AI is slower than this, Nixon inserts the rules cleanup instead.</div>
      </div>
      <div class="control">
        <input id="timeout" type="range" min="1000" max="15000" step="500" bind:value={s.llm.timeout_ms} />
        <span class="num">{(s.llm.timeout_ms / 1000).toFixed(1)} s</span>
      </div>
    </div>
    <div class="setting stack">
      <div class="row">
        <div class="text grow">
          <div class="label">Test cleanup</div>
          <div class="desc">Runs a fixed sample sentence through the current settings.</div>
        </div>
        <button class="btn" type="button" onclick={testLlm} disabled={testing}>
          <Icon name="play" size={14} /> {testing ? "Testing…" : "Test"}
        </button>
      </div>
      {#if testResult}
        <div class="notice {testResult.ok ? '' : 'danger'}" role="status">
          <Icon name={testResult.ok ? "check" : "alert"} size={15} />
          <span>{testResult.text}</span>
        </div>
      {/if}
    </div>
  </section>

  <h2 class="section-title">Privacy</h2>
  <section class="card">
    {@render toggle("Local only", "Never send anything off this computer. Uses local speech and Ollama or rules for cleanup.", () => s.privacy.local_only, (v) => (s.privacy.local_only = v))}
    {#if localOnlyConflict}
      <div class="setting"><div class="notice warn grow"><Icon name="alert" size={15} /> Local only overrides your cloud speech or Claude Code choice above.</div></div>
    {/if}
    {@render toggle("Zero retention", "Don't keep a history of what you dictate.", () => s.privacy.zero_retention, (v) => (s.privacy.zero_retention = v))}
    {@render toggle("Keep audio recordings", "Save a WAV file of each dictation next to its history entry.", () => s.privacy.store_audio, (v) => (s.privacy.store_audio = v))}
  </section>

  <h2 class="section-title">Advanced</h2>
  <section class="card">
    {@render toggle("Developer mode", "Code terms, camelCase and snake_case, and file tags like @utils.ts in AI IDEs.", () => s.developer_mode, (v) => (s.developer_mode = v))}
    {@render toggle("Read nearby text", "Use text around the cursor to spell names and match the conversation.", () => s.read_nearby_text, (v) => (s.read_nearby_text = v))}
    {@render toggle("Learn from my edits", "When you fix a name or term right after dictating, add it to the dictionary.", () => s.learn_from_edits, (v) => (s.learn_from_edits = v))}
    <div class="setting">
      <div class="text">
        <div class="label">Setup guide</div>
        <div class="desc">Run the system check and practice dictation again.</div>
      </div>
      <a class="btn" href="#/onboarding">Open</a>
    </div>
  </section>
</div>

<style>
  .num {
    font-variant-numeric: tabular-nums;
    color: var(--text-2);
    font-size: 13px;
    width: 56px;
    text-align: right;
  }
  input[type="range"] {
    flex: 1;
    accent-color: var(--accent);
  }
  .notice {
    align-items: flex-start;
  }
  .notice :global(svg) {
    margin-top: 2px;
  }
  .notice span {
    white-space: pre-wrap;
  }
</style>
