import { motion, useAnimationControls } from "motion/react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { plateMetrics } from "@/lib/plate";
import { cn } from "@/lib/utils";
import { useToasts } from "@/store/toast";

/**
 * A spawn name as a San Andreas licence plate. Clicking copies the name
 * (as written in the mod) to the clipboard.
 */
export function Plate({
  name,
  size = "md",
  inlineNote = true,
  className,
}: {
  name: string;
  size?: "sm" | "md";
  /** Show "Kopyalandı" next to the plate (the toast always appears). */
  inlineNote?: boolean;
  className?: string | undefined;
}) {
  const { t } = useTranslation();
  const show = useToasts((s) => s.show);
  const stamp = useAnimationControls();
  const [copied, setCopied] = useState(false);
  const m = plateMetrics(name, size);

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
        title={`${name} — ${t("plate.copyHint")}`}
        aria-label={t("plate.copyLabel", { name })}
        data-testid="plate"
        style={{ width: m.width, height: m.height }}
        className="inline-flex shrink-0 flex-col items-center justify-center gap-[1px] rounded-sm border border-plate-ink/60 bg-plate text-plate-ink shadow-[inset_0_0_0_1px_rgba(255,255,255,0.6)]"
      >
        <span
          className="leading-none font-semibold italic"
          style={{ fontSize: m.caption }}
          aria-hidden
        >
          San Andreas
        </span>
        <span
          className="font-plate leading-none whitespace-nowrap uppercase"
          style={{ fontSize: m.font }}
        >
          {m.text}
        </span>
      </motion.button>
      {copied && inlineNote && (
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
