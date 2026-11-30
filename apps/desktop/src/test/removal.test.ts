import { describe, expect, it } from "vitest";
import { removalStatus } from "@/lib/removal";

describe("removal progress", () => {
  it("counts mods by the share of the work done", () => {
    const s = removalStatus(
      { stage: "writing", done: 69, total: 212, mods: 106, rebuilds: 0 },
      4000,
    );
    expect(s.mods).toBe(34);
    expect(s.ratio).toBeCloseTo(69 / 212);
    expect(s.secondsLeft).toBe(8);
  });

  it("rebuilding packs is the first half", () => {
    const s = removalStatus({ stage: "building", done: 1, total: 2, mods: 10, rebuilds: 2 }, 500);
    expect(s.ratio).toBe(0.25);
    expect(s.secondsLeft).toBeNull();
  });

  it("starts at zero without progress", () => {
    expect(removalStatus(null, 0)).toEqual({ ratio: 0, mods: 0, secondsLeft: null });
  });

  it("gives no time estimate while packs are rebuilt, then counts bytes", () => {
    expect(
      removalStatus({ stage: "building", done: 0, total: 1, mods: 1, rebuilds: 1 }, 9000)
        .secondsLeft,
    ).toBeNull();
    const w = removalStatus({ stage: "writing", done: 50, total: 100, mods: 1, rebuilds: 1 }, 9000);
    expect(w.ratio).toBe(0.75);
    expect(w.secondsLeft).toBe(3);
  });
});
