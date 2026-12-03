import { motion } from "motion/react";
import { useTranslation } from "react-i18next";
import type { InstallProgress } from "@/lib/api";
import { formatBytes } from "@/lib/format";

/**
 * The garage door that comes down over the report while the install runs.
 * It shows the real progress; the parent removes it (inside AnimatePresence)
 * as soon as the install ends, so it never holds the user up.
 */
export function Shutter({ progress }: { progress: InstallProgress | null }) {
  const { t } = useTranslation();
  const ratio = progress && progress.total > 0 ? progress.done / progress.total : 0;
  return (
    <motion.div
      data-testid="shutter"
      className="fixed inset-0 z-50 flex items-center justify-center overflow-hidden"
      style={{
        background:
          "repeating-linear-gradient(to bottom, #2b3039 0px, #2b3039 15px, #1f232a 15px, #1f232a 18px)",
      }}
      initial={{ y: "-100%" }}
      animate={{ y: 0 }}
      exit={{ y: "-100%", transition: { duration: 0.4, ease: [0.4, 0, 0.2, 1] } }}
      transition={{ duration: 0.35, ease: [0.4, 0, 1, 1] }}
      role="status"
      aria-live="polite"
    >
      <div className="w-80 max-w-[80%] space-y-2 rounded-md bg-background/85 px-5 py-4 text-center shadow-lg shadow-black/40">
        <p className="text-sm">
          {progress
            ? t(`shutter.${progress.stage}`, {
                done: progress.bytes ? formatBytes(progress.done) : progress.done,
                total: progress.bytes ? formatBytes(progress.total) : progress.total,
              })
            : t("shutter.starting")}
        </p>
        <div className="h-1.5 overflow-hidden rounded-full bg-border">
          <motion.div
            className="h-full origin-left rounded-full bg-primary"
            initial={false}
            animate={{ scaleX: progress?.stage === "writing" ? 0.5 + ratio * 0.5 : ratio * 0.5 }}
            transition={{ duration: 0.2 }}
          />
        </div>
      </div>
      <div className="absolute inset-x-0 bottom-0 h-3 bg-[#14161b]" aria-hidden />
    </motion.div>
  );
}
