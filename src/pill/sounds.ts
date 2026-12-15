// Start/stop cues synthesized with Web Audio, so the app ships no sound files.
import type { Cue } from "./transitions";

let ctx: AudioContext | null = null;

function tone(ac: AudioContext, freq: number, at: number, dur: number, gain: number) {
  const osc = ac.createOscillator();
  const env = ac.createGain();
  osc.type = "sine";
  osc.frequency.setValueAtTime(freq, at);
  env.gain.setValueAtTime(0, at);
  env.gain.linearRampToValueAtTime(gain, at + 0.012);
  env.gain.exponentialRampToValueAtTime(0.0001, at + dur);
  osc.connect(env).connect(ac.destination);
  osc.start(at);
  osc.stop(at + dur + 0.02);
}

export function playCue(cue: Cue): void {
  try {
    ctx ??= new AudioContext();
    if (ctx.state === "suspended") void ctx.resume();
    const t = ctx.currentTime + 0.01;
    // Rising pair for start, falling pair for stop: soft, short, distinguishable.
    const [a, b] = cue === "start" ? [660, 880] : [740, 554];
    tone(ctx, a, t, 0.09, 0.07);
    tone(ctx, b, t + 0.07, 0.13, 0.07);
  } catch {
    /* audio unavailable: cues are optional */
  }
}
