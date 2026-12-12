/** "12.3 MB" etc. */
export function formatBytes(n: number): string {
  if (n < 1024) return `${String(n)} B`;
  const units = ["KB", "MB", "GB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v.toFixed(v < 10 ? 1 : 0)} ${units[i] ?? "GB"}`;
}

/**
 * Time left for a big archive from the run's elapsed time and its steady
 * ratio (reading and unpacking together); null until it can be guessed
 * (after 2 s and 1 %).
 */
export function etaSeconds(ratio: number, elapsedMs: number | null): number | null {
  if (elapsedMs === null || elapsedMs < 2000 || ratio < 0.01 || ratio >= 1) return null;
  return Math.round(((elapsedMs / 1000) * (1 - ratio)) / ratio);
}
