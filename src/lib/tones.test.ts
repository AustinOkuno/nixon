import { describe, expect, it } from "vitest";
import { TONES, toneExample } from "./tones";

describe("toneExample", () => {
  it("renders a distinct example per tone for every category", () => {
    for (const cat of ["personal", "work", "email", "other"] as const) {
      const set = new Set(TONES.map((t) => toneExample(cat, t)));
      expect(set.size).toBe(TONES.length);
    }
  });
  it("very casual is lowercase without a final period", () => {
    const s = toneExample("personal", "very-casual");
    expect(s).toBe(s.toLowerCase());
    expect(s.endsWith(".")).toBe(false);
  });
  it("excited uses an exclamation mark", () => {
    expect(toneExample("work", "excited")).toContain("!");
  });
});
