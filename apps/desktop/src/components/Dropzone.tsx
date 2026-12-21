import { FileArchive, FolderOpen, Package, UploadCloud } from "lucide-react";
import { motion, useAnimationControls } from "motion/react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { useMotionOff } from "@/lib/motion";

/**
 * Drop target for mod archives. While files hover over the window the edge
 * lights up in lamp orange and breathes; a drop pulls the content in.
 */
export function Dropzone({
  dragging,
  busy,
  drops,
  onPickFiles,
  onPickFolder,
  onPickPack,
}: {
  dragging: boolean;
  busy: boolean;
  /** Incremented on every drop. */
  drops: number;
  onPickFiles: () => void;
  onPickFolder: () => void;
  /** M7a: opens a `.gfpack` mod pack. */
  onPickPack: () => void;
}) {
  const { t } = useTranslation();
  const off = useMotionOff();
  const pull = useAnimationControls();

  useEffect(() => {
    if (drops > 0 && !off) {
      void pull.start({
        scale: [1, 0.94, 1],
        opacity: [1, 0.7, 1],
        transition: { duration: 0.25 },
      });
    }
  }, [drops, off, pull]);

  return (
    <div
      data-testid="dropzone"
      data-dragging={dragging}
      className="relative flex h-36 flex-col items-center justify-center rounded-lg border-2 border-dashed border-border bg-card/40"
    >
      {dragging && (
        <>
          <motion.div
            aria-hidden
            className="pointer-events-none absolute -inset-0.5 rounded-lg border-2 border-primary"
            initial={{ opacity: 0 }}
            animate={off ? { opacity: 1 } : { opacity: [0.55, 1, 0.55] }}
            transition={
              off ? { duration: 0 } : { duration: 1.6, repeat: Infinity, ease: "easeInOut" }
            }
          />
          <motion.div
            aria-hidden
            className="pointer-events-none absolute inset-0 rounded-lg bg-primary/[0.06]"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.15 }}
          />
        </>
      )}
      <motion.div animate={pull} className="flex flex-col items-center gap-3">
        <UploadCloud
          className={dragging ? "size-7 text-primary" : "size-7 text-muted-foreground"}
          aria-hidden
        />
        <p className="text-sm text-muted-foreground">
          {busy ? t("install.working") : t("install.dropzone")}
        </p>
        <div className="flex gap-2">
          <Button size="sm" variant="secondary" disabled={busy} onClick={onPickFiles}>
            <FileArchive aria-hidden />
            {t("install.pickFiles")}
          </Button>
          <Button size="sm" variant="secondary" disabled={busy} onClick={onPickFolder}>
            <FolderOpen aria-hidden />
            {t("install.pickFolder")}
          </Button>
          <Button size="sm" variant="secondary" disabled={busy} onClick={onPickPack}>
            <Package aria-hidden />
            {t("pack.openButton")}
          </Button>
        </div>
      </motion.div>
    </div>
  );
}
