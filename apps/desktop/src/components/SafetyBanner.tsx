import { ShieldAlert, Undo2 } from "lucide-react";
import { useTranslation } from "react-i18next";

/**
 * Persistent reminders required by the spec (section 8). Rendered by the layout
 * on every screen; not dismissible by design.
 */
export function SafetyBanner() {
  const { t } = useTranslation();
  return (
    <div
      role="note"
      aria-label="safety"
      className="flex flex-col gap-1 border-b border-warning/30 bg-warning/10 px-5 py-2 text-xs text-warning"
    >
      <p className="flex items-center gap-2">
        <ShieldAlert className="size-3.5 shrink-0" aria-hidden />
        {t("banner.online")}
      </p>
      <p className="flex items-center gap-2 text-warning/80">
        <Undo2 className="size-3.5 shrink-0" aria-hidden />
        {t("banner.backup")}
      </p>
    </div>
  );
}
