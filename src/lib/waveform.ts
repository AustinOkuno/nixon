// Turns ~30 Hz `audio-level` samples into a scrolling bar waveform for the pill.

const ATTACK = 0.6;
const RELEASE = 0.3;

function clamp01(x: number): number {
  return Number.isFinite(x) ? Math.min(1, Math.max(0, x)) : 0;
}

/** Envelope follower: rise quickly on speech, decay gently so bars don't flicker. */
export function smoothLevel(prev: number, input: number): number {
  const x = clamp01(input);
  return prev + (x - prev) * (x > prev ? ATTACK : RELEASE);
}

/** Fixed-length history of bar heights (0..1), newest on the right. */
export class LevelHistory {
  static readonly FLOOR = 0.12;
  private values: number[];
  private level = 0;

  constructor(readonly size: number) {
    this.values = new Array(size).fill(LevelHistory.FLOOR);
  }

  push(input: number): void {
    this.level = smoothLevel(this.level, input);
    // Square-root curve lifts quiet speech (RMS levels are small) into view.
    const height = LevelHistory.FLOOR + (1 - LevelHistory.FLOOR) * Math.sqrt(this.level);
    this.values.push(Math.min(1, height));
    this.values.shift();
  }

  bars(): readonly number[] {
    return this.values;
  }

  reset(): void {
    this.level = 0;
    this.values.fill(LevelHistory.FLOOR);
  }
}
