import { useTranslation } from "react-i18next";
import type { InstalledReplace } from "@/lib/api";
import type { ModReplace } from "@/lib/replaces";

/** Lines shown on a card; the rest are in the card's menu. */
export const CARD_LINES = 2;

/**
 * One line per replaced model (M5a): what it replaces (yellow); with other
 * mods replacing the same model, which mod the game uses, the rival and the
 * choice. A card shows the first two; "+N daha" points to the menu.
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
  const shown = replaces.slice(0, CARD_LINES);
  const more = replaces.length - shown.length;
  return (
    <>
      {shown.map(({ part, total, winner, used, others }) => {
        const head = t("replace.lineHead", {
          model: part.model,
          kind: t(`replace.category.${part.category}`),
        });
        return (
          <p
            key={`${part.model}#${String(part.partIndex)}`}
            className={total > 1 ? "text-xs text-destructive" : "text-xs text-warning"}
            data-testid="replace-badge"
          >
            {total === 1 ? (
              t("replace.badge", { line: head })
            ) : winner ? (
              <span data-testid="replace-used">
                {t("replace.usedHere", {
                  line: head,
                  others: others.map((o) => o.modName).join(", "),
                })}
              </span>
            ) : (
              <>
                {t("replace.usedElsewhere", { line: head, name: used.modName })}
                {" · "}
                <button
                  type="button"
                  disabled={busy}
                  className="font-medium text-primary hover:underline disabled:opacity-40"
                  onClick={(e) => {
                    e.stopPropagation();
                    onUse(part);
                  }}
                >
                  {t("replace.useThis")}
                </button>
              </>
            )}
          </p>
        );
      })}
      {replaces.some((r) => r.part.category === "data") && (
        <p className="text-xs text-warning" data-testid="replace-data-build">
          {t("replace.dataBuild")}
        </p>
      )}
      {more > 0 && (
        <p className="text-xs text-muted-foreground" data-testid="replace-more">
          {t("replace.more", { count: more })}
        </p>
      )}
    </>
  );
}
