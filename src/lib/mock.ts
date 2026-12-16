// In-memory stand-in for the Rust backend, used when the UI runs in a plain browser.
// Dev helper: window.__nixonMock.emit("pill-state", { state: "recording" }) etc.

import { defaultSettings, modelFile, modelName } from "./defaults";
import type { DictEntry, EventMap, EventName, HistoryEntry, Settings, Snippet, Stats } from "./types";

type Handler = (payload: never) => void;

export interface MockBackend {
  invoke<T>(cmd: string, args: Record<string, unknown>): Promise<T>;
  listen<E extends EventName>(event: E, handler: (p: EventMap[E]) => void): () => void;
  emit<E extends EventName>(event: E, payload: EventMap[E]): void;
}

declare global {
  interface Window {
    __nixonMock?: MockBackend & { reset(patch?: Partial<Settings>): void };
  }
}

const SETTINGS_KEY = "nixon-mock-settings";
const MIN = 60_000;

function sampleHistory(now: number): HistoryEntry[] {
  const rows: [number, string, string, string, string, string][] = [
    [4, "slack", "work-message", "dictation",
      "um so the build is green again uh I'll merge the release branch after lunch",
      "The build is green again. I'll merge the release branch after lunch."],
    [38, "Code", "code", "dictation",
      "rename the function parse chord to normalize chord in at file hotkey dot rs",
      "Rename the function `parseChord` to `normalizeChord` in @hotkey.rs."],
    [95, "thunderbird", "email", "dictation",
      "hi maria thanks for the update thursday at two actually three pm works for me best austin",
      "Hi Maria,\n\nThanks for the update. Thursday at 3 pm works for me.\n\nBest,\nAustin"],
    [180, "firefox", "ai-chat", "dictation",
      "can you explain how tauri events differ from commands and when I should use each one",
      "Can you explain how Tauri events differ from commands, and when I should use each one?"],
    [26 * 60, "Signal", "personal-message", "dictation",
      "hey are you still up for dinner tonight I can book a table for eight",
      "Hey, are you still up for dinner tonight? I can book a table for eight"],
    [27 * 60, "obsidian", "document", "dictation",
      "things to pack for the trip one passport two chargers three the blue jacket",
      "Things to pack for the trip:\n1. Passport\n2. Chargers\n3. The blue jacket"],
    [28 * 60, "slack", "work-message", "command",
      "make this more concise",
      "Shipping Friday; QA sign-off pending."],
    [3 * 24 * 60, "Discord", "personal-message", "dictation",
      "lol yes I saw that video it was so good",
      "lol yes I saw that video, it was so good"],
    [4 * 24 * 60, "outlook", "email", "dictation",
      "hi team quick reminder that the office is closed on monday so plan your deploys accordingly",
      "Hi team,\n\nQuick reminder that the office is closed on Monday, so please plan your deploys accordingly.\n\nThanks"],
    [6 * 24 * 60, "gedit", "other", "dictation",
      "remember to renew the domain before friday",
      "Remember to renew the domain before Friday."],
  ];
  return rows.map(([agoMin, app, category, kind, raw, cleaned], i) => {
    const words = cleaned.split(/\s+/).filter(Boolean).length;
    return {
      id: rows.length - i,
      created_at: now - agoMin * MIN,
      raw,
      cleaned,
      app,
      category,
      kind,
      words,
      duration_ms: Math.round((words / 150) * 60_000) + 600,
      audio_path: null,
      stt_ms: 280 + (i % 3) * 60,
      llm_ms: i % 4 === 3 ? 0 : 900 + (i % 5) * 120,
      total_ms: 340 + (i % 3) * 60 + (i % 4 === 3 ? 0 : 900 + (i % 5) * 120),
      used_llm: i % 4 !== 3,
    };
  });
}

const sampleDictionary = (): DictEntry[] => [
  { id: 1, word: "Tauri", sounds_like: ["tory", "tawry"], auto_learned: false },
  { id: 2, word: "Okuno", sounds_like: ["oh kuno", "okono"], auto_learned: true },
  { id: 3, word: "kubectl", sounds_like: ["cube control", "cube cuddle"], auto_learned: false },
  { id: 4, word: "Nixon", sounds_like: [], auto_learned: false },
  { id: 5, word: "Svelte", sounds_like: ["svelt", "swelt"], auto_learned: true },
];

const sampleSnippets = (): Snippet[] => [
  { id: 1, trigger: "my calendar link", expansion: "https://cal.com/austin" },
  { id: 2, trigger: "my address", expansion: "221B Baker Street\nLondon NW1 6XE" },
  {
    id: 3,
    trigger: "thanks for reaching out",
    expansion: "Thanks for reaching out! I'll get back to you within one business day.",
  },
];

function loadSettings(): Settings {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    if (raw) return { ...defaultSettings(), ...JSON.parse(raw) };
  } catch {
    /* ignore corrupt or unavailable storage */
  }
  return { ...defaultSettings(), onboarded: true };
}

const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));
const clone = <T>(v: T): T => structuredClone(v);

export function createMock(): MockBackend {
  const now = Date.now();
  let settings = loadSettings();
  let history = sampleHistory(now);
  let dictionary = sampleDictionary();
  let snippets = sampleSnippets();
  let nextId = 100;
  const downloaded = new Set<string>(["ggml-base.bin"]);
  const handlers = new Map<string, Set<Handler>>();

  const emit = <E extends EventName>(event: E, payload: EventMap[E]) => {
    for (const h of handlers.get(event) ?? []) (h as (p: EventMap[E]) => void)(payload);
  };

  const persist = () => {
    try {
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
    } catch {
      /* ignore */
    }
  };

  // Settings saved in another mock page (main <-> pill) arrive as storage events.
  window.addEventListener("storage", (e) => {
    if (e.key !== SETTINGS_KEY) return;
    settings = loadSettings();
    emit("settings-changed", clone(settings));
  });

  const stats = (): Stats => {
    const words = history.reduce((n, h) => n + h.words, 0);
    return {
      total_words: 48_210 + words,
      total_dictations: 1_874 + history.length,
      avg_wpm: 142.6,
      time_saved_minutes: 851.3,
      current_streak_days: 6,
      longest_streak_days: 19,
      words_today: history
        .filter((h) => now - h.created_at < 12 * 60 * MIN)
        .reduce((n, h) => n + h.words, 0),
    };
  };

  const commands: Record<string, (a: Record<string, unknown>) => unknown> = {
    get_settings: () => settings,
    save_settings: (a) => {
      settings = clone(a.settings as Settings);
      persist();
      emit("settings-changed", clone(settings));
    },
    list_history: (a) => {
      const q = ((a.query as string | null) ?? "").toLowerCase();
      const rows = q
        ? history.filter((h) => h.raw.toLowerCase().includes(q) || h.cleaned.toLowerCase().includes(q))
        : history;
      const offset = Number(a.offset ?? 0);
      return rows.slice(offset, offset + Number(a.limit ?? 50));
    },
    delete_history: (a) => {
      history = history.filter((h) => h.id !== a.id);
      emit("history-changed", null);
    },
    clear_history: () => {
      history = [];
      emit("history-changed", null);
    },
    set_hotkey_capture: () => {},
    update_history: (a) => {
      history = history.map((h) => (h.id === a.id ? { ...h, cleaned: String(a.cleaned) } : h));
      emit("history-changed", null);
    },
    copy_text: async (a) => {
      await navigator.clipboard?.writeText(String(a.text)).catch(() => undefined);
    },
    reinsert: () => undefined,
    list_dictionary: () => dictionary,
    upsert_dictionary: (a) => {
      const e = a.entry as DictEntry;
      if (e.id === 0) {
        const id = nextId++;
        dictionary = [...dictionary, { ...e, id }];
        return id;
      }
      dictionary = dictionary.map((d) => (d.id === e.id ? e : d));
      return e.id;
    },
    delete_dictionary: (a) => {
      dictionary = dictionary.filter((d) => d.id !== a.id);
    },
    list_snippets: () => snippets,
    upsert_snippet: (a) => {
      const s = a.snippet as Snippet;
      if (s.id === 0) {
        const id = nextId++;
        snippets = [...snippets, { ...s, id }];
        return id;
      }
      snippets = snippets.map((x) => (x.id === s.id ? s : x));
      return s.id;
    },
    delete_snippet: (a) => {
      snippets = snippets.filter((s) => s.id !== a.id);
    },
    get_stats: stats,
    list_microphones: () => ["Built-in Microphone", "Blue Yeti USB", "Jabra Evolve2 65"],
    system_check: () => ({
      os: "linux",
      session: "x11",
      microphone_ok: true,
      input_control_ok: true,
      claude_cli: { found: true, version: "2.1.4 (Claude Code)" },
      model: {
        name: settings.stt.local_model,
        present: downloaded.has(settings.stt.local_model),
        path: `~/.local/share/nixon/models/${settings.stt.local_model}`,
      },
      notes: [],
    }),
    download_model: async (a) => {
      const name = String(a.name);
      const total = name.includes("large") ? 574_000_000 : name.includes("small") ? 488_000_000 : 147_951_465;
      for (let i = 1; i <= 20; i++) {
        await delay(120);
        emit("model-progress", { name, downloaded: Math.round((total * i) / 20), total });
      }
      downloaded.add(modelFile(modelName(name)));
    },
    test_llm: async () => {
      await delay(900);
      return "Let's meet at 3 pm on Thursday. I'll bring the slides.";
    },
  };

  const mock: MockBackend = {
    async invoke<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
      const fn = commands[cmd];
      if (!fn) throw `mock: unknown command ${cmd}`;
      await delay(30);
      return clone(await fn(args)) as T;
    },
    listen(event, handler) {
      const set = handlers.get(event) ?? new Set();
      set.add(handler as Handler);
      handlers.set(event, set);
      return () => set.delete(handler as Handler);
    },
    emit,
  };

  window.__nixonMock = {
    ...mock,
    reset(patch = {}) {
      settings = { ...defaultSettings(), ...patch };
      persist();
      emit("settings-changed", clone(settings));
    },
  };
  return mock;
}
