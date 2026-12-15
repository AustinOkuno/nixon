import { describe, expect, it } from "vitest";
import { ChordRecorder, chordFromEvent, formatChord, keyName, type KeyLike } from "./chord";

const ev = (code: string, mods: Partial<KeyLike> = {}): KeyLike => ({
  code,
  key: "",
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe("keyName", () => {
  it("maps physical codes to backend names", () => {
    expect(keyName(ev("ControlLeft"))).toBe("Ctrl");
    expect(keyName(ev("ControlRight"))).toBe("Ctrl");
    expect(keyName(ev("AltLeft"))).toBe("Alt");
    // The backend sees right Alt as AltGr (rdev), so a recorded chord must say so too.
    expect(keyName(ev("AltRight"))).toBe("AltGr");
    expect(keyName(ev("ShiftLeft"))).toBe("Shift");
    expect(keyName(ev("MetaLeft"))).toBe("Meta");
    expect(keyName(ev("OSLeft"))).toBe("Meta");
    expect(keyName(ev("Space"))).toBe("Space");
    expect(keyName(ev("Escape"))).toBe("Escape");
    expect(keyName(ev("KeyK"))).toBe("K");
    expect(keyName(ev("Digit7"))).toBe("7");
    expect(keyName(ev("F13"))).toBe("F13");
    expect(keyName(ev("F24"))).toBe("F24");
  });

  it("rejects keys the backend cannot bind", () => {
    expect(keyName(ev("F25"))).toBeNull();
    expect(keyName(ev("Tab"))).toBeNull();
    expect(keyName(ev("Unidentified"))).toBeNull();
  });

  it("falls back to `key` when `code` is empty", () => {
    expect(keyName({ ...ev(""), key: "Control" })).toBe("Ctrl");
    expect(keyName({ ...ev(""), key: "AltGraph" })).toBe("AltGr");
    expect(keyName({ ...ev(""), key: "q" })).toBe("Q");
  });
});

describe("formatChord", () => {
  it("orders modifiers Ctrl, Alt, Shift, Meta before other keys", () => {
    expect(formatChord(["Meta", "Ctrl"])).toBe("Ctrl+Meta");
    expect(formatChord(["Space", "Shift", "Alt"])).toBe("Alt+Shift+Space");
    expect(formatChord(["K", "Meta", "Shift", "Alt", "Ctrl"])).toBe("Ctrl+Alt+Shift+Meta+K");
  });
  it("dedupes and returns empty for nothing", () => {
    expect(formatChord(["Ctrl", "Ctrl"])).toBe("Ctrl");
    expect(formatChord([])).toBe("");
  });
});

describe("chordFromEvent", () => {
  it("combines held modifier flags with the pressed key", () => {
    expect(chordFromEvent(ev("KeyD", { ctrlKey: true, shiftKey: true }))).toBe("Ctrl+Shift+D");
  });
  it("supports modifier-only chords", () => {
    expect(chordFromEvent(ev("MetaLeft", { ctrlKey: true, metaKey: true }))).toBe("Ctrl+Meta");
  });
  it("returns null for unsupported keys", () => {
    expect(chordFromEvent(ev("Tab", { ctrlKey: true }))).toBeNull();
  });
});

describe("ChordRecorder", () => {
  it("emits the widest chord once every key is released", () => {
    const r = new ChordRecorder();
    expect(r.down(ev("ControlLeft", { ctrlKey: true }))).toBe("Ctrl");
    expect(r.down(ev("MetaLeft", { ctrlKey: true, metaKey: true }))).toBe("Ctrl+Meta");
    expect(r.up(ev("MetaLeft", { ctrlKey: true }))).toBeNull();
    expect(r.up(ev("ControlLeft"))).toBe("Ctrl+Meta");
  });

  it("ignores key repeat and resets between recordings", () => {
    const r = new ChordRecorder();
    r.down(ev("AltLeft", { altKey: true }));
    r.down(ev("AltLeft", { altKey: true }));
    r.down(ev("Space", { altKey: true }));
    r.up(ev("Space", { altKey: true }));
    expect(r.up(ev("AltLeft"))).toBe("Alt+Space");
    r.down(ev("F9"));
    expect(r.up(ev("F9"))).toBe("F9");
  });

  it("drops unsupported keys without breaking the chord", () => {
    const r = new ChordRecorder();
    r.down(ev("ControlLeft", { ctrlKey: true }));
    r.down(ev("Tab", { ctrlKey: true }));
    r.up(ev("Tab", { ctrlKey: true }));
    expect(r.up(ev("ControlLeft"))).toBe("Ctrl");
  });
});
