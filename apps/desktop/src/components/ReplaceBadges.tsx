import { useTranslation } from "react-i18next";
import type { InstalledReplace } from "@/lib/api";
import type { ModReplace } from "@/lib/replaces";

/**
 * Card badge: what the mod replaces (yellow); with another mod replacing the
 * same model, a warning and the choice which one the game uses.
 */
export function ReplaceBadges({
  replaces,
  busy,
  onUse,
}: {
  replaces: ModReplace[];
  busy: boolean;
  onUse: (p: InstalledReplace) => void;
}) {
  const { t } = useTranslation();
  return (
    <>
      {replaces.map(({ part, total, winner }) => {
        const what = { model: part.model, kind: t(`replace.category.${part.category}`) };
        return (
          <div
            key={`${part.model}#${String(part.partIndex)}`}
            className="space-y-0.5 text-xs"
            data-testid="replace-badge"
          >
            <p
              className={total > 1 ? "font-medium text-destructive" : "font-medium text-warning"}
              title={t("replace.badgeHint")}
            >
              {total > 1
                ? t("replace.badgeConflict", { count: total, model: part.model })
                : t("replace.badge", what)}
            </p>
            {total > 1 &&
              (winner ? (
                <p className="text-success" data-testid="replace-used">
                  {t("replace.winner")}
                </p>
              ) : (
                <button
                  type="button"
                  disabled={busy}
                  className="font-medium text-primary hover:underline disabled:opacity-40"
                  onClick={(e) => {
                    e.stopPropagation();
                    onUse(part);
                  }}
                >
                  {t("replace.makeWinner")}
                </button>
              ))}
          </div>
        );
      })}
    </>
  );
}
