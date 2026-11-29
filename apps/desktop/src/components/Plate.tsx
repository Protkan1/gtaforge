import { motion, useAnimationControls } from "motion/react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/lib/utils";
import { useToasts } from "@/store/toast";

/**
 * A spawn name as a San Andreas licence plate. Clicking copies the name
 * (as written in the mod) to the clipboard.
 */
export function Plate({
  name,
  size = "md",
  className,
}: {
  name: string;
  size?: "sm" | "md";
  className?: string | undefined;
}) {
  const { t } = useTranslation();
  const show = useToasts((s) => s.show);
  const stamp = useAnimationControls();
  const [copied, setCopied] = useState(false);

  const copy = () => {
    void stamp.start({ scale: [1, 0.9, 1], transition: { duration: 0.18 } });
    void navigator.clipboard
      .writeText(name)
      .then(() => {
        setCopied(true);
        show(t("plate.copied"));
        setTimeout(() => {
          setCopied(false);
        }, 1400);
      })
      .catch(() => undefined);
  };

  return (
    <span className={cn("inline-flex items-center gap-2", className)}>
      <motion.button
        type="button"
        animate={stamp}
        onClick={(e) => {
          e.stopPropagation();
          copy();
        }}
        title={t("plate.copyHint")}
        aria-label={t("plate.copyLabel", { name })}
        data-testid="plate"
        className={cn(
          "inline-flex flex-col items-center justify-center rounded-sm border border-plate-ink/60 bg-plate text-plate-ink shadow-[inset_0_0_0_1px_rgba(255,255,255,0.6)]",
          size === "sm" ? "h-7 min-w-14 px-1.5" : "h-9 min-w-[4.5rem] px-2",
        )}
      >
        <span
          className={cn(
            "leading-none font-semibold italic",
            size === "sm" ? "text-[6px]" : "text-[7px]",
          )}
          aria-hidden
        >
          San Andreas
        </span>
        <span
          className={cn(
            "font-plate leading-none uppercase",
            size === "sm" ? "text-[13px]" : "text-base",
          )}
        >
          {name}
        </span>
      </motion.button>
      {copied && (
        <motion.span
          initial={{ opacity: 0, x: -4 }}
          animate={{ opacity: 1, x: 0 }}
          className="text-xs text-muted-foreground"
          role="status"
        >
          {t("plate.copiedShort")}
        </motion.span>
      )}
    </span>
  );
}
