import { describe, expect, it } from "vitest";
import { LevelHistory, smoothLevel } from "./waveform";

describe("smoothLevel", () => {
  it("rises fast and falls slowly", () => {
    const up = smoothLevel(0, 1);
    const down = smoothLevel(1, 0);
    expect(up).toBeGreaterThan(0.5);
    expect(down).toBeGreaterThan(0.5);
    expect(1 - down).toBeLessThan(up);
  });
  it("clamps input to 0..1 and ignores NaN", () => {
    expect(smoothLevel(0, 5)).toBeLessThanOrEqual(1);
    expect(smoothLevel(0.3, -2)).toBeGreaterThanOrEqual(0);
    expect(smoothLevel(0.3, Number.NaN)).toBeCloseTo(smoothLevel(0.3, 0));
  });
  it("converges to a steady input", () => {
    let v = 0;
    for (let i = 0; i < 60; i++) v = smoothLevel(v, 0.4);
    expect(v).toBeCloseTo(0.4, 3);
  });
});

describe("LevelHistory", () => {
  it("starts flat at the floor and keeps a fixed length", () => {
    const h = new LevelHistory(5);
    expect(h.bars()).toHaveLength(5);
    expect(new Set(h.bars()).size).toBe(1);
    for (let i = 0; i < 20; i++) h.push(0.8);
    expect(h.bars()).toHaveLength(5);
  });
  it("shifts newest values in on the right", () => {
    const h = new LevelHistory(4);
    h.push(1);
    const bars = h.bars();
    expect(bars[3]).toBeGreaterThan(bars[0]);
  });
  it("boosts quiet speech so it is visible", () => {
    const h = new LevelHistory(3);
    h.push(0.05);
    const last = h.bars()[2];
    expect(last).toBeGreaterThan(0.2);
    expect(last).toBeLessThanOrEqual(1);
  });
  it("reset clears to the floor", () => {
    const h = new LevelHistory(3);
    h.push(1);
    h.reset();
    expect(new Set(h.bars()).size).toBe(1);
  });
});
