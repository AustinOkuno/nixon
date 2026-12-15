# Nixon product spec

Personal AI voice dictation app (Wispr Flow-style). Source: Austin's project brief, plus decisions
made at kickoff (bottom).

## Goal
A desktop app that lets you dictate into ANY text field in ANY app. You hold a hotkey, speak
naturally, and polished text is typed where the cursor is. It should feel about 3x faster than
typing and need almost no editing afterward.

## Core loop
1. Hold a global push-to-talk hotkey (Ctrl+Win on Windows, Ctrl+Super on Linux) and speak.
2. Audio is recorded from the selected mic. A small floating "pill" shows a live waveform.
3. On release: speech-to-text (Whisper-class model) gives a raw transcript.
4. An LLM cleanup pass turns the raw transcript into final text.
5. Insert into the focused app: save clipboard, paste with simulated Ctrl+V, restore clipboard.
   Fall back to simulated typing if pasting fails.
Target: well under 1 second from key release to inserted text.

## Main features
- Works system-wide, no per-app plugins.
- Push-to-talk (hold) and hands-free (double-tap to start, tap to stop).
- AI cleanup: remove fillers and false starts; punctuation, capitalization, paragraphs;
  self-corrections ("meet at 2, actually 3pm" → "meet at 3pm"); spoken lists → bullets/numbers;
  keep meaning and voice, never add content.
- Context awareness: active app/window (optionally nearby text) sets tone and format; spell names
  using what's on screen.
- Personal dictionary that learns from the user's corrections after insertion.
- Snippets: spoken trigger phrases expand to saved text.
- Styles: per-category tone (personal, work, email, other).
- Command mode: select text, hold a second hotkey, speak an instruction; selection is replaced.
  Can also answer quick questions.
- Multilingual: 100+ languages, auto-detected, mid-sentence switching.
- Whisper mode: quiet/whispered speech (gain + tuned model).
- Developer mode: code terms, camelCase/snake_case, file tags in AI IDEs ("at file utils dot ts").
- History: searchable, raw vs cleaned, copy or re-insert.
- Stats: words dictated, WPM, time saved, streaks.
- Settings: hotkey rebinding, mic, sounds, launch at login, pill position, language, per-app overrides.
- Privacy: local-only option, zero-retention mode, never store audio by default.
- Onboarding: permissions walkthrough and a practice dictation.
- Later / optional: team sharing, mobile keyboard.

## Non-goals (v1)
Meeting transcription, speaker diarization, always-listening wake words.

## Kickoff decisions
- Platforms: Windows and Linux Mint (X11 first; Wayland degrades gracefully).
- Shell: Tauri 2 (Rust). UI: Svelte 5 + TypeScript.
- LLM: Claude Code CLI (`claude -p`) on Austin's own subscription; pluggable OpenAI-compatible
  (Ollama) and rules-only.
- STT: local whisper.cpp by default; pluggable OpenAI-compatible cloud (Groq etc.).
- Personal use: no accounts, no code signing, no distribution.
