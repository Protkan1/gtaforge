import { CircleAlert, Info, OctagonX } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

export type NoteLevel = "blocker" | "warning" | "info";

const STYLE: Record<NoteLevel, string> = {
  blocker: "bg-destructive/10 text-destructive",
  warning: "bg-warn-surface text-warning",
  info: "bg-raised text-muted-foreground",
};

const ICON = { blocker: OctagonX, warning: CircleAlert, info: Info } as const;

/** A small boxed note with an icon: blocker, warning (a real problem) or info. */
export function NoteBox({
  level,
  children,
  action,
  className,
}: {
  level: NoteLevel;
  children: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  const Icon = ICON[level];
  return (
    <div
      data-level={level}
      className={cn(
        "flex items-start gap-2 rounded-md px-3 py-2 text-[13px]",
        STYLE[level],
        className,
      )}
    >
      <Icon className="mt-0.5 size-4 shrink-0" aria-hidden />
      <div className="min-w-0 flex-1 leading-snug">{children}</div>
      {action}
    </div>
  );
}
