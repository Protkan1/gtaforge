import { motion } from "motion/react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { RemoveProgress } from "@/lib/api";
import { useMotionOff } from "@/lib/motion";
import { removalStatus } from "@/lib/removal";

const LAMPS = 24;

/**
 * The garage door in reverse while mods are removed: a row of headlights
 * goes dark one by one, with a real counter, a bar, the time left and a
 * note not to close the window. Covers the whole window, so nothing else
 * can be started meanwhile.
 */
export function RemovalOverlay({
  progress,
  title,
}: {
  progress: RemoveProgress | null;
  title: string;
}) {
  const { t } = useTranslation();
  const off = useMotionOff();
  const [started] = useState(() => Date.now());
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => {
      setNow(Date.now());
    }, 500);
    return () => {
      clearInterval(id);
    };
  }, []);
  const s = removalStatus(progress, now - started);
  const lit = Math.round(LAMPS * (1 - s.ratio));
  return (
    <motion.div
      data-testid="removal-overlay"
      role="alertdialog"
      aria-modal="true"
      aria-label={title}
      className="fixed inset-0 z-50 flex items-center justify-center"
      style={{
        background:
          "repeating-linear-gradient(to bottom, #2b3039 0px, #2b3039 15px, #1f232a 15px, #1f232a 18px)",
      }}
      initial={off ? { opacity: 0 } : { y: "-100%" }}
      animate={off ? { opacity: 1 } : { y: 0 }}
      exit={off ? { opacity: 0 } : { y: "-100%", transition: { duration: 0.4 } }}
      transition={{ duration: 0.35, ease: [0.4, 0, 1, 1] }}
    >
      <div className="w-[26rem] max-w-[90%] space-y-4 rounded-md bg-background/90 px-6 py-5 shadow-xl shadow-black/50">
        <p className="font-display text-lg">{title}</p>
        <div className="flex justify-between" aria-hidden>
          {Array.from({ length: LAMPS }, (_, i) => (
            <span
              key={i}
              className={
                i < lit
                  ? "size-2 rounded-full bg-primary shadow-[0_0_8px_2px_rgba(242,163,58,0.55)]"
                  : "size-2 rounded-full bg-border transition-colors duration-500"
              }
            />
          ))}
        </div>
        <div role="status" aria-live="polite" className="space-y-2">
          <p className="text-sm tabular-nums" data-testid="removal-count">
            {progress
              ? t("removal.count", { done: s.mods, total: progress.mods })
              : t("removal.starting")}
          </p>
          <div className="h-1.5 overflow-hidden rounded-full bg-border">
            <motion.div
              className="h-full origin-left rounded-full bg-primary"
              initial={false}
              animate={{ scaleX: s.ratio }}
              transition={{ duration: 0.2 }}
            />
          </div>
          <p className="text-xs text-muted-foreground tabular-nums">
            {progress ? t(`removal.stage.${progress.stage}`) : ""}
            {s.secondsLeft !== null && ` · ${t("removal.left", { s: s.secondsLeft })}`}
          </p>
        </div>
        <p className="text-xs text-warning">{t("removal.keepOpen")}</p>
      </div>
    </motion.div>
  );
}
