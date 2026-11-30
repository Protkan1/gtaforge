import { describe, expect, it } from "vitest";
import { place } from "@/lib/placement";

const viewport = { width: 1200, height: 800 };
const menu = { width: 180, height: 120 };

describe("floating placement", () => {
  it("opens below when there is room", () => {
    const p = place({ top: 100, left: 900, width: 32, height: 32 }, menu, viewport);
    expect(p.side).toBe("below");
    expect(p.top).toBe(136);
    // Right edges line up.
    expect(p.left + menu.width).toBe(932);
  });

  it("opens above near the bottom edge (Garage bottom row)", () => {
    const p = place({ top: 740, left: 900, width: 32, height: 32 }, menu, viewport);
    expect(p.side).toBe("above");
    expect(p.top + menu.height).toBeLessThanOrEqual(740);
  });

  it("moves left near the right edge and right near the left edge", () => {
    const right = place({ top: 100, left: 1190, width: 10, height: 10 }, menu, viewport, {
      align: "center",
    });
    expect(right.left + menu.width).toBeLessThanOrEqual(viewport.width - 8);
    const left = place({ top: 100, left: 0, width: 10, height: 10 }, menu, viewport, {
      align: "center",
    });
    expect(left.left).toBe(8);
  });

  it("tooltips prefer above and fall back below at the top edge", () => {
    const tip = { width: 120, height: 28 };
    expect(
      place({ top: 300, left: 500, width: 20, height: 8 }, tip, viewport, { prefer: "above" }).side,
    ).toBe("above");
    expect(
      place({ top: 10, left: 500, width: 20, height: 8 }, tip, viewport, { prefer: "above" }).side,
    ).toBe("below");
  });

  it("stays inside a window too small for either side", () => {
    const p = place({ top: 60, left: 50, width: 32, height: 32 }, menu, {
      width: 300,
      height: 150,
    });
    expect(p.top).toBeGreaterThanOrEqual(8);
    expect(p.top + menu.height).toBeLessThanOrEqual(150 - 8 + 0.001);
  });
});
