import { ChevronDown, CircleCheck, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import type { ItemProgress } from "@/lib/api";
import { etaSeconds, formatBytes } from "@/lib/format";
import { useMotionOff } from "@/lib/motion";
import { useFloating } from "@/lib/placement";
import { useErrorText } from "@/lib/useErrorText";
import { cn } from "@/lib/utils";

type Stage = ItemProgress["stage"];
const FINISHED: readonly Stage[] = ["done", "failed", "cancelled"];

const SEGMENT: Record<Stage, string> = {
  queued: "bg-border",
  reading: "bg-primary/35",
  unpacking: "bg-primary/35",
  analysing: "bg-primary/35",
  done: "bg-primary",
  failed: "bg-destructive",
  cancelled: "bg-muted-foreground/40",
};

/** How far an item is while it is read and unpacked, when the backend
 * reports bytes (A49): both phases as one ratio. */
function unpackRatio(item: ItemProgress): number | null {
  if (item.stage !== "reading" && item.stage !== "unpacking") return null;
  if (!item.totalBytes || item.doneBytes == null) return null;
  return Math.min(1, Math.max(0, item.ratio ?? item.doneBytes / item.totalBytes));
}

/** One archive: a street lamp that lights up when its analysis is done. */
function Segment({ item }: { item: ItemProgress }) {
  const { t } = useTranslation();
  const off = useMotionOff();
  const working =
    item.stage === "reading" || item.stage === "unpacking" || item.stage === "analysing";
  const ratio = unpackRatio(item);
  const label =
    ratio !== null
      ? `${item.name} · ${t(`install.stage.${item.stage}`)} · ${formatBytes(item.doneBytes ?? 0)} / ${formatBytes(item.totalBytes ?? 0)}`
      : `${item.name} · ${t(`install.stage.${item.stage}`)}`;
  const anchor = useRef<HTMLDivElement>(null);
  const tip = useRef<HTMLSpanElement>(null);
  const [hover, setHover] = useState(false);
  const { style } = useFloating(anchor, tip, hover, { prefer: "above", align: "center" });
  const show = () => {
    setHover(true);
  };
  const hide = () => {
    setHover(false);
  };
  return (
    <div
      ref={anchor}
      className="relative h-2 min-w-3 flex-1 rounded-full bg-border outline-offset-4"
      onMouseEnter={show}
      onMouseLeave={hide}
      onFocus={show}
      onBlur={hide}
      tabIndex={0}
      aria-label={label}
      data-stage={item.stage}
      data-testid="segment"
    >
      <motion.div
        key={item.stage}
        className={cn("absolute inset-0 rounded-full", SEGMENT[item.stage])}
        initial={item.stage === "done" && !off ? { opacity: 0.3 } : false}
        animate={
          item.stage === "done" && !off
            ? { opacity: [0.3, 1, 0.55, 1] }
            : working && !off
              ? { opacity: [0.5, 1, 0.5] }
              : { opacity: 1 }
        }
        transition={
          working
            ? { duration: 1.4, repeat: Infinity, ease: "easeInOut" }
            : { duration: 0.35, times: [0, 0.35, 0.55, 1] }
        }
      />
      {ratio !== null && (
        <div
          aria-hidden
          data-testid="segment-fill"
          className="absolute inset-y-0 left-0 rounded-full bg-primary"
          style={{ width: `${String(Math.round(ratio * 100))}%` }}
        />
      )}
      {item.stage === "done" && (
        // sodium glow
        <motion.div
          aria-hidden
          className="pointer-events-none absolute -inset-1.5 rounded-full bg-primary blur-md"
          initial={{ opacity: off ? 0.25 : 0 }}
          animate={{ opacity: off ? 0.25 : [0, 0.55, 0.25] }}
          transition={{ duration: 0.4 }}
        />
      )}
      {hover &&
        createPortal(
          <span
            ref={tip}
            role="tooltip"
            style={style}
            className="pointer-events-none z-50 rounded-md bg-raised px-2.5 py-1.5 text-xs whitespace-nowrap text-foreground shadow-lg shadow-black/30"
          >
            {label}
          </span>,
          document.body,
        )}
    </div>
  );
}

/**
 * The analysis progress strip under the drop zone: one segment per
 * archive, a count on the left and Cancel on the right. When everything is
 * finished a light sweep closes it into a one-line summary that can be
 * opened for the per-archive details.
 */
export function AnalysisStrip({
  items,
  running,
  elapsedMs,
  onCancel,
  cancelling,
}: {
  items: ItemProgress[];
  running: boolean;
  elapsedMs: number | null;
  onCancel: () => void;
  cancelling: boolean;
}) {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const off = useMotionOff();
  // The parent remounts the strip (key) for every new analysis run.
  const [swept, setSwept] = useState(false);
  const [open, setOpen] = useState(false);
  const phase = running ? "strip" : off || swept ? "summary" : "sweep";
  // A live clock for the time-left estimate (the page's own elapsed time is
  // set only when the run ends). The strip is remounted for every run.
  const [startedAt] = useState(() => Date.now());
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!running) return;
    const id = setInterval(() => {
      setNow(Date.now());
    }, 1000);
    return () => {
      clearInterval(id);
    };
  }, [running]);

  useEffect(() => {
    if (running || off || swept) return;
    const id = setTimeout(() => {
      setSwept(true);
    }, 420);
    return () => {
      clearTimeout(id);
    };
  }, [running, off, swept]);

  const total = items[0]?.total ?? items.length;
  // The largest item still unpacking, shown by name with its bytes (A49).
  const big = items
    .filter((i) => unpackRatio(i) !== null && (i.totalBytes ?? 0) >= 256 * 1024 * 1024)
    .sort((a, b) => (b.totalBytes ?? 0) - (a.totalBytes ?? 0))[0];
  const finished = items.filter((i) => FINISHED.includes(i.stage)).length;
  const failed = items.filter((i) => i.stage === "failed").length;
  const seconds =
    elapsedMs === null
      ? null
      : (elapsedMs / 1000).toLocaleString(i18n.language, {
          minimumFractionDigits: 1,
          maximumFractionDigits: 1,
        });

  return (
    <div className="mt-3" data-testid="analysis-strip" data-phase={phase}>
      <AnimatePresence mode="wait" initial={false}>
        {phase !== "summary" ? (
          <motion.div
            key="strip"
            className="relative flex items-center gap-4 overflow-hidden rounded-md bg-card px-4 py-2.5"
            exit={{ opacity: 0, scaleY: 0.6 }}
            transition={{ duration: 0.15 }}
          >
            <p className="shrink-0 text-sm tabular-nums" aria-live="polite">
              {running && total > 0 && finished === total
                ? t("strip.report")
                : t("strip.running", { done: finished, total })}
            </p>
            <div className="flex flex-1 items-center gap-1.5">
              {items.map((it) => (
                <Segment key={it.index} item={it} />
              ))}
            </div>
            {big && (
              <p
                className="shrink-0 text-xs text-muted-foreground tabular-nums"
                data-testid="strip-bytes"
              >
                {(big.doneBytes ?? 0) > (big.totalBytes ?? 0) ? (
                  <>
                    {t("strip.bytesNested", {
                      name: big.name,
                      done: formatBytes(big.doneBytes ?? 0),
                    })}
                    <span
                      className="relative mt-1 block h-1 overflow-hidden rounded-full bg-muted"
                      aria-hidden
                    >
                      <span className="absolute inset-y-0 block w-1/3 animate-[disk-scan_1.2s_ease-in-out_infinite] rounded-full bg-primary" />
                    </span>
                  </>
                ) : (
                  <>
                    {t(big.stage === "reading" ? "strip.bytesReading" : "strip.bytes", {
                      name: big.name,
                      done: formatBytes(big.doneBytes ?? 0),
                      total: formatBytes(big.totalBytes ?? 0),
                      percent: Math.round((unpackRatio(big) ?? 0) * 100),
                    })}
                    {(() => {
                      const eta = etaSeconds(unpackRatio(big) ?? 0, now - startedAt);
                      if (eta === null) return null;
                      return ` · ${
                        eta < 60
                          ? t("strip.etaSeconds", { count: Math.max(1, eta) })
                          : t("strip.etaMinutes", { count: Math.ceil(eta / 60) })
                      }`;
                    })()}
                    <span
                      className="mt-1 block h-1 overflow-hidden rounded-full bg-muted"
                      aria-hidden
                    >
                      <span
                        className="block h-full rounded-full bg-primary transition-[width]"
                        style={{ width: `${String(Math.round((unpackRatio(big) ?? 0) * 100))}%` }}
                      />
                    </span>
                  </>
                )}
              </p>
            )}
            <Button size="sm" variant="ghost" disabled={!running || cancelling} onClick={onCancel}>
              <X aria-hidden />
              {t("install.cancel")}
            </Button>
            {phase === "sweep" && (
              <motion.div
                aria-hidden
                className="pointer-events-none absolute inset-y-0 w-1/3 bg-gradient-to-r from-transparent via-primary/25 to-transparent"
                initial={{ x: "-100%" }}
                animate={{ x: "300%" }}
                transition={{ duration: 0.4, ease: "easeInOut" }}
              />
            )}
          </motion.div>
        ) : (
          <motion.div
            key="summary"
            initial={{ opacity: 0, y: -2 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.18 }}
          >
            <button
              type="button"
              className="flex w-full items-center gap-2 rounded-md px-1 py-1.5 text-left text-sm text-muted-foreground hover:text-foreground"
              aria-expanded={open}
              onClick={() => {
                setOpen(!open);
              }}
              data-testid="analysis-summary"
            >
              <CircleCheck className="size-4 text-success" aria-hidden />
              <span>
                {t("strip.summary", { count: finished })}
                {seconds !== null && ` · ${t("strip.seconds", { s: seconds })}`}
                {failed > 0 && ` · ${t("strip.failed", { count: failed })}`}
              </span>
              <ChevronDown
                className={cn("ml-auto size-4 transition-transform", open && "rotate-180")}
                aria-hidden
              />
            </button>
            {open && (
              <ul className="mt-1 space-y-1 rounded-md bg-card px-4 py-3 text-sm">
                {items.map((it) => (
                  <li key={it.index} className="flex flex-wrap items-baseline gap-x-3">
                    <span
                      className={cn("size-2 shrink-0 self-center rounded-full", SEGMENT[it.stage])}
                      aria-hidden
                    />
                    <span className="min-w-0 truncate">{it.name}</span>
                    <span className="text-xs text-muted-foreground">
                      {it.stage === "failed"
                        ? errorText({ code: it.code ?? "E_INSTALL", message: it.message ?? "" })
                        : t(`install.stage.${it.stage}`)}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
