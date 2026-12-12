import { etaSeconds } from "@/lib/format";

describe("time left for a big archive", () => {
  it("waits for 2 s and 1 % before guessing", () => {
    expect(etaSeconds(0.5, null)).toBeNull();
    expect(etaSeconds(0.5, 1500)).toBeNull();
    expect(etaSeconds(0.005, 10_000)).toBeNull();
    expect(etaSeconds(1, 10_000)).toBeNull();
  });
  it("scales the elapsed time by what is left", () => {
    expect(etaSeconds(0.25, 30_000)).toBe(90);
    expect(etaSeconds(0.5, 4000)).toBe(4);
  });
});
