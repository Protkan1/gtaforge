import { Ellipsis } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useFloating } from "@/lib/placement";
import { cn } from "@/lib/utils";

export interface MenuItem {
  label: string;
  icon?: ReactNode;
  danger?: boolean;
  onSelect: () => void;
}

/**
 * "⋯" button with a small menu; Escape or a click outside closes it. The
 * menu opens below the button, or above it when there is no room, and is
 * kept inside the window (it lives in a portal, so lists cannot clip it).
 */
export function ActionMenu({
  label,
  items,
  className,
  disabled = false,
}: {
  label: string;
  items: MenuItem[];
  className?: string;
  /** While another action runs: the menu cannot be opened. */
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  // The exiting menu keeps the props of its last render (open), so a ref
  // tells whether a click may still run an action.
  const live = useRef(false);
  useEffect(() => {
    live.current = open;
  }, [open]);
  const { style, side } = useFloating(button, menu, open, { prefer: "below", align: "end" });

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node;
      if (!button.current?.contains(t) && !menu.current?.contains(t)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div className={cn("relative", className)}>
      <button
        ref={button}
        type="button"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        className="flex size-8 disabled:pointer-events-none disabled:opacity-40 items-center justify-center rounded-md text-muted-foreground hover:bg-raised hover:text-foreground"
        onClick={(e) => {
          e.stopPropagation();
          if (!disabled) setOpen(!open);
        }}
      >
        <Ellipsis className="size-4" aria-hidden />
      </button>
      {createPortal(
        <AnimatePresence>
          {open && (
            <motion.div
              ref={menu}
              role="menu"
              aria-label={label}
              data-side={side}
              style={style}
              initial={{ opacity: 0, y: side === "below" ? -4 : 4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.12 }}
              className="z-50 min-w-44 rounded-md bg-raised p-1 shadow-xl shadow-black/40"
            >
              {items.map((it) => (
                <button
                  key={it.label}
                  type="button"
                  role="menuitem"
                  className={cn(
                    "flex w-full items-center gap-2 rounded-sm px-3 py-2 text-left text-sm hover:bg-card [&_svg]:size-4",
                    it.danger ? "text-destructive" : "text-foreground",
                  )}
                  onClick={(e) => {
                    e.stopPropagation();
                    // A closing menu stays on screen for its exit animation:
                    // a second click there must not run the action again.
                    if (!live.current) return;
                    live.current = false;
                    setOpen(false);
                    it.onSelect();
                  }}
                >
                  {it.icon}
                  {it.label}
                </button>
              ))}
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </div>
  );
}
