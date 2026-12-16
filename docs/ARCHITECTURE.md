# Architecture

```
crates/nixon-core   pure logic, unit-tested on any machine
  hotkey      chord parsing + push-to-talk / hands-free / command state machine
  context     focused app → category (chat, email, code...)    styles   category → tone
  audio       DSP: downmix, resample 16k, levels, gain, trim, silence gate, WAV
  stt/        Transcriber trait; cloud (OpenAI-compatible); whisper (feature local-whisper)
  llm/        Llm trait with prepare-at-keydown; claude_cli; openai (Ollama...)
  cleanup/    rules (deterministic) + prompt (LLM prompts, output guard)
  dictionary  snippets  devmode  learn (corrections → dictionary)
  store       SQLite: settings, history, dictionary, snippets      stats
  pipeline    Engine::begin / finish_dictation / finish_command → Outcome
src-tauri           OS shell: key listener, mic capture, pill + main windows, tray,
                    clipboard paste / typing, active window, selection capture, autostart,
                    focused field text (field_text: UIA / AT-SPI) for nearby text + edit learning
src/                Svelte UI: main window (index.html) and pill (pill.html)
```

## Windows
- `main` – settings app (index.html). Hash routes: `#/home` (stats), `#/history`, `#/dictionary`,
  `#/snippets`, `#/styles`, `#/settings`, `#/onboarding`.
- `pill` – pill.html. 220×56, transparent, undecorated, always on top, skip taskbar, never takes focus.
  Hidden when idle.

## IPC contract (Tauri commands; JSON shapes = serde of the core types)
| command | args | returns |
|---|---|---|
| `get_settings` | – | `Settings` |
| `save_settings` | `settings: Settings` | `()` (applies hotkeys, autostart, pill position live) |
| `list_history` | `query?: string, limit: number, offset: number` | `HistoryEntry[]` |
| `delete_history` | `id` | `()` |
| `clear_history` | – | `()` |
| `update_history` | `id, cleaned` | `()` (user fixed a dictation; learns dictionary words from the diff) |
| `set_hotkey_capture` | `active: bool` | `()` (Settings is recording a chord: global hotkeys suspended) |
| `copy_text` | `text` | `()` |
| `reinsert` | `text` | `()` (hides main window, waits, inserts into the app focused before) |
| `list_dictionary` / `upsert_dictionary(entry)` / `delete_dictionary(id)` | | `DictEntry[]` / `id` / `()` |
| `list_snippets` / `upsert_snippet(snippet)` / `delete_snippet(id)` | | `Snippet[]` / `id` / `()` |
| `get_stats` | – | `Stats` |
| `list_microphones` | – | `string[]` |
| `system_check` | – | `SystemCheck` (below) |
| `download_model` | `name: string` (model name or file, see `stt::models::MODELS`) | `()`; progress via `model-progress` events |
| `test_llm` | – | `string` (cleanup of a fixed sample, or the error) |

`SystemCheck = { os: "windows"|"linux", session: "windows"|"x11"|"wayland"|"unknown",
microphone_ok: bool, input_control_ok: bool, claude_cli: { found: bool, version?: string },
model: { name: string, present: bool, path: string }, notes: string[] }`

## Events (backend → UI)
| event | payload |
|---|---|
| `pill-state` | `{ state: "idle"|"recording"|"processing"|"error", mode?: "push-to-talk"|"hands-free"|"command", message?: string }` |
| `audio-level` | `number` 0..1, ~30 Hz while recording |
| `dictation-result` | `{ raw, text, used_llm, llm_note?, timings: {stt_ms, llm_ms, total_ms}, error? }` |
| `model-progress` | `{ name, downloaded, total }` |
| `history-changed` | – |
| `settings-changed` | `Settings` |

Serde note: enum values are kebab-case of the Rust names, e.g. `LlmProvider::OpenAiCompatible` is
`"open-ai-compatible"`. `src/lib/types.ts` mirrors the Rust types by hand: change both together.
