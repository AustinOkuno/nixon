// Mirrors of the Rust types in crates/nixon-core (serde JSON shapes).
// Enums serialize as kebab-case strings; Option<T> is `T | null`.

// ---- settings.rs ----

export type PillPosition = "bottom-center" | "top-center" | "bottom-left" | "bottom-right";
export type SttProvider = "local" | "cloud";
export type LlmProvider = "claude-cli" | "open-ai-compatible" | "rules-only";

export interface SttSettings {
  provider: SttProvider;
  /** Model file name inside the models dir, e.g. "ggml-base.bin". */
  local_model: string;
  cloud_url: string;
  cloud_model: string;
  /** Read from env var NIXON_STT_API_KEY when empty. */
  cloud_api_key: string;
}

export interface LlmSettings {
  provider: LlmProvider;
  claude_bin: string;
  claude_model: string;
  openai_url: string;
  openai_model: string;
  openai_api_key: string;
  timeout_ms: number;
}

export interface StyleSettings {
  personal: Tone;
  work: Tone;
  email: Tone;
  other: Tone;
}

export interface AppOverride {
  matcher: string;
  category: AppCategory;
  tone: Tone | null;
  disabled: boolean;
}

export interface PrivacySettings {
  local_only: boolean;
  zero_retention: boolean;
  store_audio: boolean;
}

export interface Settings {
  hotkey: string;
  command_hotkey: string;
  double_tap_ms: number;
  /** `null` = system default input device. */
  microphone: string | null;
  sounds: boolean;
  launch_at_login: boolean;
  pill_position: PillPosition;
  /** Language hint ("en", "es") or "auto". */
  language: string;
  stt: SttSettings;
  llm: LlmSettings;
  styles: StyleSettings;
  app_overrides: AppOverride[];
  privacy: PrivacySettings;
  whisper_mode: boolean;
  developer_mode: boolean;
  read_nearby_text: boolean;
  learn_from_edits: boolean;
  onboarded: boolean;
}

// ---- context.rs / styles.rs ----

export type AppCategory =
  | "personal-message"
  | "work-message"
  | "email"
  | "code"
  | "ai-chat"
  | "document"
  | "other";

export type Tone = "formal" | "casual" | "very-casual" | "excited";

// ---- store.rs / stats.rs / dictionary.rs / snippets.rs ----

export interface HistoryEntry {
  id: number;
  /** Unix millis. */
  created_at: number;
  raw: string;
  cleaned: string;
  app: string;
  category: string;
  duration_ms: number;
  words: number;
  kind: "dictation" | "command" | (string & {});
  audio_path: string | null;
  stt_ms: number;
  llm_ms: number;
  total_ms: number;
  used_llm: boolean;
}

export interface Stats {
  total_words: number;
  total_dictations: number;
  avg_wpm: number;
  time_saved_minutes: number;
  current_streak_days: number;
  longest_streak_days: number;
  words_today: number;
}

export interface DictEntry {
  /** 0 = new entry (insert). */
  id: number;
  word: string;
  sounds_like: string[];
  auto_learned: boolean;
}

export interface Snippet {
  /** 0 = new snippet (insert). */
  id: number;
  trigger: string;
  expansion: string;
}

// ---- IPC-only shapes (docs/ARCHITECTURE.md) ----

export interface SystemCheck {
  os: "windows" | "linux";
  session: "windows" | "x11" | "wayland" | "unknown";
  microphone_ok: boolean;
  input_control_ok: boolean;
  claude_cli: { found: boolean; version?: string | null };
  model: { name: string; present: boolean; path: string };
  notes: string[];
}

export type PillStateName = "idle" | "recording" | "processing" | "error";
export type RecordingMode = "push-to-talk" | "hands-free" | "command";

export interface PillState {
  state: PillStateName;
  mode?: RecordingMode | null;
  message?: string | null;
}

export interface Timings {
  stt_ms: number;
  llm_ms: number;
  total_ms: number;
}

export interface DictationResult {
  raw: string;
  text: string;
  used_llm: boolean;
  llm_note?: string | null;
  timings: Timings;
  error?: string | null;
}

export interface ModelProgress {
  name: string;
  downloaded: number;
  /** Null when the server sent no Content-Length. */
  total: number | null;
  /** Set on the final event of a failed download. */
  error?: string | null;
}

/** Event name -> payload type, for every backend -> UI event. */
export interface EventMap {
  "pill-state": PillState;
  "audio-level": number;
  "dictation-result": DictationResult;
  "model-progress": ModelProgress;
  "history-changed": null;
  "settings-changed": Settings | null;
}

export type EventName = keyof EventMap;
