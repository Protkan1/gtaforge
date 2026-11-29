import { useReducedMotion } from "motion/react";
import { useSettings } from "@/store/settings";

/** True when animations should be instant (OS setting or "Animasyonları azalt"). */
export function useMotionOff(): boolean {
  const os = useReducedMotion() ?? false;
  const own = useSettings((s) => s.reduceMotion);
  return os || own;
}
