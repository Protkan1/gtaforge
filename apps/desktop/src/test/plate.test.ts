import { plateMetrics } from "@/lib/plate";

describe("plateMetrics", () => {
  it("keeps short names at full size and the 2:1 ratio", () => {
    const m = plateMetrics("f40", "md");
    expect(m.font).toBe(16);
    expect(m.width).toBe(72);
    expect(m.height).toBe(36);
  });

  it("shrinks long names first, then widens without changing the ratio", () => {
    const mid = plateMetrics("m3g80cs", "md");
    expect(mid.font).toBeLessThan(16);
    expect(mid.width).toBe(72);
    const long = plateMetrics("XKF40COMPETIZIONE", "md");
    expect(long.font).toBe(10);
    expect(long.width).toBeGreaterThan(72);
    expect(long.height).toBeCloseTo(long.width / 2);
  });
});
