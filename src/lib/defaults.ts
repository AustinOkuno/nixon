import type { Settings } from "./types";

/** Same values as `Settings::default()` in nixon-core. */
export function defaultSettings(): Settings {
  return {
    hotkey: "Ctrl+Meta",
    command_hotkey: "Ctrl+Alt",
    double_tap_ms: 350,
    microphone: null,
    sounds: true,
    launch_at_login: false,
    pill_position: "bottom-center",
    language: "auto",
    stt: {
      provider: "local",
      local_model: "ggml-base.bin",
      cloud_url: "https://api.groq.com/openai/v1/audio/transcriptions",
      cloud_model: "whisper-large-v3-turbo",
      cloud_api_key: "",
    },
    llm: {
      provider: "claude-cli",
      claude_bin: "claude",
      claude_model: "haiku",
      openai_url: "http://localhost:11434/v1/chat/completions",
      openai_model: "llama3.2",
      openai_api_key: "",
      timeout_ms: 6000,
    },
    styles: { personal: "casual", work: "formal", email: "formal", other: "formal" },
    app_overrides: [],
    privacy: { local_only: false, zero_retention: false, store_audio: false },
    whisper_mode: false,
    developer_mode: false,
    read_nearby_text: false,
    learn_from_edits: true,
    onboarded: false,
  };
}

/** Local whisper.cpp models offered in the picker. Sizes are approximate download sizes. */
export const LOCAL_MODELS: { name: string; label: string; size: string; note: string }[] = [
  { name: "tiny", label: "Tiny", size: "75 MB", note: "Fastest, rough accuracy" },
  { name: "tiny.en", label: "Tiny (English)", size: "75 MB", note: "Fastest, English only" },
  { name: "base", label: "Base", size: "142 MB", note: "Good default, all languages" },
  { name: "base.en", label: "Base (English)", size: "142 MB", note: "Good default, English only" },
  { name: "small", label: "Small", size: "466 MB", note: "More accurate, slower" },
  { name: "small.en", label: "Small (English)", size: "466 MB", note: "More accurate, English only" },
  { name: "large-v3-turbo-q5_0", label: "Large v3 Turbo (q5)", size: "547 MB", note: "Best quality per MB" },
  { name: "large-v3-turbo", label: "Large v3 Turbo", size: "1.5 GB", note: "Best quality, needs a fast CPU/GPU" },
];

export const modelFile = (name: string) => `ggml-${name}.bin`;
export const modelName = (file: string) => file.replace(/^ggml-/, "").replace(/\.bin$/, "");

export const LANGUAGES: { code: string; label: string }[] = [
  { code: "auto", label: "Auto-detect" },
  { code: "en", label: "English" },
  { code: "es", label: "Spanish" },
  { code: "fr", label: "French" },
  { code: "de", label: "German" },
  { code: "it", label: "Italian" },
  { code: "pt", label: "Portuguese" },
  { code: "nl", label: "Dutch" },
  { code: "sv", label: "Swedish" },
  { code: "da", label: "Danish" },
  { code: "no", label: "Norwegian" },
  { code: "fi", label: "Finnish" },
  { code: "pl", label: "Polish" },
  { code: "cs", label: "Czech" },
  { code: "ro", label: "Romanian" },
  { code: "hu", label: "Hungarian" },
  { code: "el", label: "Greek" },
  { code: "tr", label: "Turkish" },
  { code: "ru", label: "Russian" },
  { code: "uk", label: "Ukrainian" },
  { code: "ar", label: "Arabic" },
  { code: "he", label: "Hebrew" },
  { code: "hi", label: "Hindi" },
  { code: "bn", label: "Bengali" },
  { code: "ur", label: "Urdu" },
  { code: "fa", label: "Persian" },
  { code: "zh", label: "Chinese" },
  { code: "ja", label: "Japanese" },
  { code: "ko", label: "Korean" },
  { code: "vi", label: "Vietnamese" },
  { code: "th", label: "Thai" },
  { code: "id", label: "Indonesian" },
  { code: "ms", label: "Malay" },
  { code: "tl", label: "Tagalog" },
];
