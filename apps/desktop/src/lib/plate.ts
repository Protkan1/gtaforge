/** Size of a plate badge: the text shrinks for long names; if it would get
 * too small the plate widens, always keeping its 2:1 ratio. */
export interface PlateMetrics {
  width: number;
  height: number;
  font: number;
  caption: number;
}

const BASE = {
  sm: { width: 56, font: 13, min: 8.5 },
  md: { width: 72, font: 16, min: 10 },
} as const;

/** Width of one narrow bold upper-case glyph, in em (Archivo at wdth 70). */
const GLYPH_EM = 0.52;

export function plateMetrics(name: string, size: "sm" | "md"): PlateMetrics {
  const b = BASE[size];
  const len = Math.max(1, name.length);
  const pad = b.width * 0.2;
  const fit = (b.width - pad) / (len * GLYPH_EM);
  const font = Math.max(b.min, Math.min(b.font, fit));
  const width = Math.max(b.width, len * font * GLYPH_EM + pad);
  return { width, height: width / 2, font, caption: Math.max(5.5, width * 0.105) };
}
