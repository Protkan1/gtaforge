import { plateMetrics } from "@/lib/plate";

describe("plateMetrics", () => {
  it("keeps short names at full size and the 2:1 ratio", () => {
    const m = plateMetrics("f40", "md");
    expect(m.font).toBe(16);
    expect(m.width).toBe(72);
    expect(m.height).toBe(36);
    expect(m.text).toBe("f40");
  });

  it("shrinks, then widens, then cuts with an ellipsis, never below the minimum", () => {
    const mid = plateMetrics("m3g80cs", "md");
    expect(mid.font).toBeLessThan(16);
    expect(mid.text).toBe("m3g80cs");
    for (const size of ["sm", "md"] as const) {
      const min = size === "sm" ? 10.5 : 12;
      const f40 = plateMetrics("XKF40COMPETIZIONE", size);
      expect(f40.font).toBe(min);
      // Small plates (picture overlay) cut it; the large ones fit it whole.
      expect(f40.text).toBe(size === "sm" ? "XKF40COMPETIZIO…" : "XKF40COMPETIZIONE");
      const long = plateMetrics("XKF40COMPETIZIONESTRADALE", size);
      expect(long.font).toBe(min);
      expect(long.height).toBeCloseTo(long.width / 2);
      expect(long.text.endsWith("…")).toBe(true);
      expect(long.text.startsWith("XKF40COMPETIZ")).toBe(true);
    }
  });
});
