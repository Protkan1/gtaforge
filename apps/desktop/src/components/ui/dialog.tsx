import { type ReactNode, useEffect } from "react";
import { cn } from "@/lib/utils";

/** Minimal modal dialog. Esc and the backdrop call `onClose`. */
export function Dialog({
  open,
  title,
  onClose,
  children,
  footer,
  className,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  className?: string;
}) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, [open, onClose]);

  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-6">
      <div className="absolute inset-0 bg-black/60" onClick={onClose} aria-hidden />
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className={cn(
          "relative w-full max-w-lg rounded-lg bg-raised p-5 text-card-foreground shadow-2xl shadow-black/40",
          className,
        )}
      >
        <h2 className="mb-3 text-lg font-semibold">{title}</h2>
        <div className="text-sm">{children}</div>
        {footer && <div className="mt-5 flex min-w-0 flex-wrap justify-end gap-2">{footer}</div>}
      </div>
    </div>
  );
}
