/**
 * Detection confidence → plain-language level. The thresholds live only
 * here; `HIGH` matches the core's `engine::CONFIDENT`.
 */
export const CONFIDENCE = { HIGH: 70, MEDIUM: 40 } as const;

export type ConfidenceLevel = "high" | "medium" | "low";

export function confidenceOf(score: number): ConfidenceLevel {
  if (score >= CONFIDENCE.HIGH) return "high";
  if (score >= CONFIDENCE.MEDIUM) return "medium";
  return "low";
}
