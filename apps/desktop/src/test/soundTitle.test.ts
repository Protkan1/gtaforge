import { describe, expect, it } from "vitest";

import { soundTitle } from "@/lib/carSounds";

describe("soundTitle (A115)", () => {
  it("makes a short name from the archive name", () => {
    expect(
      soundTitle("aq68lam52v10", "be5c3b-Lamborghini 5.2L V10 Engine Sound by Aquaphobic v3.0.rar"),
    ).toBe("Lamborghini V10 (aq68lam52v10)");
    expect(soundTitle("str020rb26", "Streiter V12 Nissan Skyline RB26 Engine Sound.zip")).toBe(
      "Streiter V12 Nissan Skyline RB26 (str020rb26)",
    );
  });

  it("falls back to the sound name", () => {
    expect(soundTitle("abc", "abc.rar")).toBe("abc");
    expect(soundTitle("abc", "")).toBe("abc");
  });
});
