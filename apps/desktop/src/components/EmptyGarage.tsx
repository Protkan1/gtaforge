import { Link } from "react-router";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";

/** Empty state of the garage: a closed shutter under a sodium lamp. */
export function EmptyGarage() {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col items-center gap-4 py-14 text-center" data-testid="empty-garage">
      <svg viewBox="0 0 240 150" className="w-60" aria-hidden>
        <defs>
          <radialGradient id="lamp" cx="50%" cy="0%" r="75%">
            <stop offset="0%" stopColor="#f2a33a" stopOpacity="0.35" />
            <stop offset="100%" stopColor="#f2a33a" stopOpacity="0" />
          </radialGradient>
        </defs>
        <rect x="0" y="0" width="240" height="150" fill="url(#lamp)" />
        <rect x="104" y="4" width="32" height="5" rx="2" fill="#f2a33a" />
        <rect x="30" y="26" width="180" height="112" rx="4" fill="#2b3039" />
        <rect x="38" y="34" width="164" height="104" fill="#23272f" />
        {Array.from({ length: 12 }, (_, i) => (
          <rect key={i} x="38" y={36 + i * 8.5} width="164" height="1.5" fill="#353a45" />
        ))}
        <rect x="108" y="124" width="24" height="5" rx="2" fill="#8b919c" opacity="0.6" />
        <rect x="0" y="138" width="240" height="12" fill="#1a1d23" />
      </svg>
      <div className="space-y-1">
        <p className="font-display text-lg">{t("installed.emptyTitle")}</p>
        <p className="text-sm text-muted-foreground">{t("installed.emptyText")}</p>
      </div>
      <Button asChild>
        <Link to="/">{t("installed.toInstall")}</Link>
      </Button>
    </div>
  );
}
