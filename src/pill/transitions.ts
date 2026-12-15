import type { PillStateName, RecordingMode } from "../lib/types";

export type Cue = "start" | "stop";

/** Which sound (if any) to play when the pill moves between states. */
export function soundFor(prev: PillStateName, next: PillStateName): Cue | null {
  if (prev === next) return null;
  if (next === "recording") return "start";
  if (prev === "recording" && next === "processing") return "stop";
  return null;
}

export function modeLabel(mode: RecordingMode | null | undefined): string | null {
  if (mode === "hands-free") return "Hands-free";
  if (mode === "command") return "Command";
  return null;
}
