---
name: platform-integration
description: Use when touching OS integration in src-tauri (hotkeys, text insertion, active window, selection capture, autostart) for Windows or Linux X11/Wayland.
---

- Hotkeys: raw key events from a low-level listener (`rdev`: Windows LL hook, X11 XRecord) feed
  `nixon_core::hotkey::HotkeyMachine`. Wayland has no global key capture: fall back to the Tauri
  global-shortcut plugin with a non-modifier chord and tell the user (onboarding shows session type).
- Insert: save clipboard → set text → send Ctrl+V (Ctrl+Shift+V in terminals on Linux) → wait
  ~150 ms → restore clipboard. If the clipboard write fails, type the text with `enigo`.
- Selection for command mode: save clipboard, send Ctrl+C, wait, read, restore.
- Active window: `x-win` (Windows + X11). On Wayland it may fail: return an empty context.
- Never inject keys while the user still holds the hotkey modifiers: wait for release, or the
  paste becomes Ctrl+Win+V.
