import { describe, expect, it } from "vitest";
import { modeLabel, soundFor } from "./transitions";

describe("soundFor", () => {
  it("plays start when recording begins", () => {
    expect(soundFor("idle", "recording")).toBe("start");
    expect(soundFor("error", "recording")).toBe("start");
  });
  it("plays stop only on recording -> processing", () => {
    expect(soundFor("recording", "processing")).toBe("stop");
    expect(soundFor("recording", "idle")).toBeNull();
    expect(soundFor("processing", "idle")).toBeNull();
  });
  it("is silent when the state does not change (mode upgrades)", () => {
    expect(soundFor("recording", "recording")).toBeNull();
  });
});

describe("modeLabel", () => {
  it("labels only the non-default modes", () => {
    expect(modeLabel("push-to-talk")).toBeNull();
    expect(modeLabel(undefined)).toBeNull();
    expect(modeLabel("hands-free")).toBe("Hands-free");
    expect(modeLabel("command")).toBe("Command");
  });
});
