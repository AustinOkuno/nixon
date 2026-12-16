// Typed wrappers for the IPC contract in docs/ARCHITECTURE.md.
// Inside Tauri these call the Rust backend; in a plain browser (vite dev/preview) they talk to
// an in-memory mock so the UI can be developed and screenshotted without the shell.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createMock } from "./mock";
import type {
  DictEntry,
  EventMap,
  EventName,
  HistoryEntry,
  Settings,
  Snippet,
  Stats,
  SystemCheck,
} from "./types";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Args = Record<string, unknown>;
type Unlisten = () => void;

const mock = inTauri ? null : createMock();

function call<T>(cmd: string, args?: Args): Promise<T> {
  return mock ? mock.invoke<T>(cmd, args ?? {}) : invoke<T>(cmd, args);
}

export const api = {
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (settings: Settings) => call<void>("save_settings", { settings }),
  setHotkeyCapture: (active: boolean) => call<void>("set_hotkey_capture", { active }),

  listHistory: (query: string, limit: number, offset: number) =>
    call<HistoryEntry[]>("list_history", { query: query.trim() || null, limit, offset }),
  deleteHistory: (id: number) => call<void>("delete_history", { id }),
  clearHistory: () => call<void>("clear_history"),
  updateHistory: (id: number, cleaned: string) => call<void>("update_history", { id, cleaned }),
  copyText: (text: string) => call<void>("copy_text", { text }),
  reinsert: (text: string) => call<void>("reinsert", { text }),

  listDictionary: () => call<DictEntry[]>("list_dictionary"),
  upsertDictionary: (entry: DictEntry) => call<number>("upsert_dictionary", { entry }),
  deleteDictionary: (id: number) => call<void>("delete_dictionary", { id }),

  listSnippets: () => call<Snippet[]>("list_snippets"),
  upsertSnippet: (snippet: Snippet) => call<number>("upsert_snippet", { snippet }),
  deleteSnippet: (id: number) => call<void>("delete_snippet", { id }),

  getStats: () => call<Stats>("get_stats"),
  listMicrophones: () => call<string[]>("list_microphones"),
  systemCheck: () => call<SystemCheck>("system_check"),
  downloadModel: (name: string) => call<void>("download_model", { name }),
  testLlm: () => call<string>("test_llm"),
};

/** Subscribe to a backend event. Resolves to an unsubscribe function. */
export async function on<E extends EventName>(
  event: E,
  handler: (payload: EventMap[E]) => void,
): Promise<Unlisten> {
  if (mock) return mock.listen(event, handler);
  return listen<EventMap[E]>(event, (e) => handler(e.payload));
}

/** Subscribe from a component; returns a sync cleanup for `$effect`/`onMount`. */
export function subscribe<E extends EventName>(
  event: E,
  handler: (payload: EventMap[E]) => void,
): Unlisten {
  let un: Unlisten | null = null;
  let done = false;
  void on(event, handler).then((u) => (done ? u() : (un = u)));
  return () => {
    done = true;
    un?.();
  };
}

/** Error text from a rejected invoke (Tauri rejects with a string). */
export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return JSON.stringify(e);
}
