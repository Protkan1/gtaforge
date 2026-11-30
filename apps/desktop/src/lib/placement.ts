import { type RefObject, useLayoutEffect, useState } from "react";

export interface Box {
  top: number;
  left: number;
  width: number;
  height: number;
}

/** Style for the floating element (plain values, usable on motion elements too). */
export interface FloatingStyle {
  position: "fixed";
  top: number;
  left: number;
  visibility: "visible" | "hidden";
}

export interface Placement {
  top: number;
  left: number;
  side: "below" | "above";
}

/**
 * Where a floating element (menu, tooltip) goes next to its anchor so it
 * stays inside the window: on the preferred side when it fits, else on the
 * other side, else on the side with more room; shifted left or right so it
 * never crosses the edges (`margin` px kept free).
 */
export function place(
  anchor: Box,
  size: { width: number; height: number },
  viewport: { width: number; height: number },
  opts: {
    prefer?: "below" | "above";
    align?: "end" | "center";
    gap?: number;
    margin?: number;
  } = {},
): Placement {
  const { prefer = "below", align = "end", gap = 4, margin = 8 } = opts;
  const below = viewport.height - (anchor.top + anchor.height) - gap - margin;
  const above = anchor.top - gap - margin;
  const fitsBelow = size.height <= below;
  const fitsAbove = size.height <= above;
  const side: Placement["side"] =
    prefer === "below"
      ? fitsBelow || (!fitsAbove && below >= above)
        ? "below"
        : "above"
      : fitsAbove || (!fitsBelow && above >= below)
        ? "above"
        : "below";
  let top = side === "below" ? anchor.top + anchor.height + gap : anchor.top - gap - size.height;
  top = Math.max(margin, Math.min(top, viewport.height - size.height - margin));
  let left =
    align === "end"
      ? anchor.left + anchor.width - size.width
      : anchor.left + anchor.width / 2 - size.width / 2;
  left = Math.max(margin, Math.min(left, viewport.width - size.width - margin));
  return { top, left, side };
}

/**
 * Fixed-position style for `floating` next to `anchor` while `open`;
 * follows window resizes and any scrolling. Render the floating element in
 * a portal so no scroll container clips it.
 */
export function useFloating(
  anchor: RefObject<HTMLElement | null>,
  floating: RefObject<HTMLElement | null>,
  open: boolean,
  opts: { prefer?: "below" | "above"; align?: "end" | "center" } = {},
): { style: FloatingStyle; side: Placement["side"] } {
  const { prefer, align } = opts;
  const [p, setP] = useState<Placement | null>(null);
  useLayoutEffect(() => {
    if (!open) return;
    const update = () => {
      const a = anchor.current?.getBoundingClientRect();
      const f = floating.current?.getBoundingClientRect();
      if (!a || !f) return;
      setP(
        place(
          { top: a.top, left: a.left, width: a.width, height: a.height },
          { width: f.width, height: f.height },
          { width: window.innerWidth, height: window.innerHeight },
          { ...(prefer ? { prefer } : {}), ...(align ? { align } : {}) },
        ),
      );
    };
    update();
    window.addEventListener("resize", update);
    window.addEventListener("scroll", update, true);
    return () => {
      window.removeEventListener("resize", update);
      window.removeEventListener("scroll", update, true);
    };
  }, [anchor, floating, open, prefer, align]);
  return {
    style: p
      ? { position: "fixed", top: p.top, left: p.left, visibility: "visible" }
      : // First frame: measured off screen, then placed.
        { position: "fixed", top: 0, left: 0, visibility: "hidden" },
    side: p?.side ?? prefer ?? "below",
  };
}
