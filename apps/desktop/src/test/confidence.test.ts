import { CONFIDENCE, confidenceOf } from "@/lib/confidence";

describe("confidenceOf", () => {
  it("uses the shared thresholds", () => {
    expect(confidenceOf(95)).toBe("high");
    expect(confidenceOf(CONFIDENCE.HIGH)).toBe("high");
    expect(confidenceOf(50)).toBe("medium");
    expect(confidenceOf(CONFIDENCE.MEDIUM)).toBe("medium");
    expect(confidenceOf(10)).toBe("low");
  });
});
