// Keyboard events -> chord strings the backend understands ("Ctrl+Meta", "Alt+Space").
// Names match nixon-core `hotkey::normalize_key`: Ctrl, Alt, Shift, Meta, Space, Escape,
// AltGr (right Alt), F1..F24, A..Z, 0..9.

export interface KeyLike {
  code: string;
  key: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export const MODIFIERS = ["Ctrl", "Alt", "Shift", "Meta"] as const;

const CODE_NAMES: Record<string, string> = {
  ControlLeft: "Ctrl",
  ControlRight: "Ctrl",
  AltLeft: "Alt",
  AltRight: "AltGr",
  ShiftLeft: "Shift",
  ShiftRight: "Shift",
  MetaLeft: "Meta",
  MetaRight: "Meta",
  OSLeft: "Meta",
  OSRight: "Meta",
  Space: "Space",
  Escape: "Escape",
};

const KEY_NAMES: Record<string, string> = {
  Control: "Ctrl",
  Alt: "Alt",
  AltGraph: "AltGr",
  Shift: "Shift",
  Meta: "Meta",
  OS: "Meta",
  Super: "Meta",
  Win: "Meta",
  " ": "Space",
  Spacebar: "Space",
  Escape: "Escape",
  Esc: "Escape",
};

function functionKey(s: string): string | null {
  const m = /^F(\d{1,2})$/.exec(s);
  if (!m) return null;
  const n = Number(m[1]);
  return n >= 1 && n <= 24 ? `F${n}` : null;
}

/** Backend key name for an event, or null if the key can't be part of a hotkey. */
export function keyName(e: Pick<KeyLike, "code" | "key">): string | null {
  const { code, key } = e;
  if (code) {
    if (CODE_NAMES[code]) return CODE_NAMES[code];
    const letter = /^Key([A-Z])$/.exec(code);
    if (letter) return letter[1];
    const digit = /^Digit([0-9])$/.exec(code);
    if (digit) return digit[1];
    return functionKey(code);
  }
  if (KEY_NAMES[key]) return KEY_NAMES[key];
  if (/^[a-z0-9]$/i.test(key)) return key.toUpperCase();
  return functionKey(key);
}

/** Canonical chord string: modifiers in Ctrl, Alt, Shift, Meta order, then other keys. */
export function formatChord(keys: Iterable<string>): string {
  const set = new Set(keys);
  const mods = MODIFIERS.filter((m) => set.has(m));
  const rest = [...set].filter((k) => !(MODIFIERS as readonly string[]).includes(k));
  return [...mods, ...rest].join("+");
}

/** Chord for a single keydown: modifier flags plus the key itself. */
export function chordFromEvent(e: KeyLike): string | null {
  const name = keyName(e);
  if (!name) return null;
  const keys: string[] = [];
  if (e.ctrlKey) keys.push("Ctrl");
  if (e.altKey) keys.push("Alt");
  if (e.shiftKey) keys.push("Shift");
  if (e.metaKey) keys.push("Meta");
  keys.push(name);
  return formatChord(keys);
}

/**
 * Records a chord from a sequence of keydown/keyup events. Every key pressed while at least
 * one key is held joins the chord; the chord is final when all keys are released. This allows
 * modifier-only chords like Ctrl+Meta, which never produce a "real" key press.
 */
export class ChordRecorder {
  private held = new Set<string>();
  private pressed = new Set<string>();

  /** Returns the chord so far (for live display). */
  down(e: KeyLike): string {
    const name = keyName(e);
    if (name) {
      if (this.held.size === 0) this.pressed.clear();
      this.held.add(name);
      this.pressed.add(name);
    }
    return formatChord(this.pressed);
  }

  /** Returns the final chord once the last held key is released, else null. */
  up(e: KeyLike): string | null {
    const name = keyName(e);
    if (!name || !this.held.delete(name)) return null;
    if (this.held.size > 0) return null;
    const chord = formatChord(this.pressed);
    this.pressed.clear();
    return chord || null;
  }

  reset(): void {
    this.held.clear();
    this.pressed.clear();
  }
}
