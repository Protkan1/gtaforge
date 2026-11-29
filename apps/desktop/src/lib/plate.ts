/** Size and text of a plate badge. Long names first shrink down to a
 * readable minimum, then the plate widens (always 2:1) up to a maximum;
 * a name that still does not fit is cut with "…" (the full name is in the
 * tooltip and is what gets copied). */
export interface PlateMetrics {
  width: number;
  height: number;
  font: number;
  caption: number;
  /** What is printed on the plate. */
  text: string;
}

const BASE = {
  sm: { width: 56, font: 13, min: 10.5, max: 104 },
  md: { width: 72, font: 16, min: 12, max: 132 },
} as const;

/** Width of one narrow bold upper-case glyph, in em (Archivo at wdth 70). */
const GLYPH_EM = 0.52;

export function plateMetrics(name: string, size: "sm" | "md"): PlateMetrics {
  const b = BASE[size];
  const len = Math.max(1, name.length);
  const pad = b.width * 0.2;
  const fit = (b.width - pad) / (len * GLYPH_EM);
  const font = Math.max(b.min, Math.min(b.font, fit));
  let width = Math.max(b.width, len * font * GLYPH_EM + pad);
  let text = name;
  if (width > b.max) {
    width = b.max;
    const chars = Math.max(2, Math.floor((b.max - pad) / (font * GLYPH_EM)));
    text = `${name.slice(0, chars - 1)}…`;
  }
  return { width, height: width / 2, font, caption: Math.max(5.5, width * 0.105), text };
}
