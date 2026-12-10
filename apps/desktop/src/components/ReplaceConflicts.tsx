import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { NoteBox } from "@/components/ui/note";
import type { ReplaceConflict } from "@/lib/api";

/**
 * Base-game models the batch replaces that another mod replaces too (M5a).
 * The game uses one; by default the newest mod is used, "keep the installed one"
 * puts it before the installed mod in LML's load order (A58).
 */
export function ReplaceConflicts({
  conflicts,
  busy,
  onChoose,
}: {
  conflicts: ReplaceConflict[];
  busy: boolean;
  /** Stores the choice for every new mod of the conflict. */
  onChoose: (c: ReplaceConflict, value: "keep" | "new") => void;
}) {
  const { t } = useTranslation();
  if (conflicts.length === 0) return null;
  return (
    <NoteBox level="warning">
      <div className="space-y-3" data-testid="replace-conflicts">
        <div>
          <p className="font-medium">{t("replace.conflictsTitle")}</p>
          <p className="text-sm text-muted-foreground">{t("replace.conflictsText")}</p>
        </div>
        <ul className="space-y-3">
          {conflicts.map((c) => {
            const canKeep = c.installed.length > 0;
            return (
              <li key={c.model} className="space-y-1 text-sm">
                <p>
                  <span className="font-mono">{c.model}</span>
                  {" · "}
                  {t(`replace.category.${c.category}`)}
                </p>
                <p className="text-muted-foreground">
                  {t("replace.newBy", { mods: c.newParts.map((p) => p.modName).join(", ") })}
                </p>
                {canKeep && (
                  <p className="text-muted-foreground">
                    {t("replace.installedBy", {
                      mods: c.installed.map((p) => p.modName).join(", "),
                    })}
                  </p>
                )}
                <p className="text-xs break-all text-muted-foreground">
                  {t("replace.files", { files: c.files.join(", ") })}
                </p>
                {canKeep && (
                  <div className="flex gap-2 pt-1" role="group" aria-label={c.model}>
                    <Button
                      size="sm"
                      variant={c.keepInstalled ? "ghost" : "secondary"}
                      aria-pressed={!c.keepInstalled}
                      disabled={busy}
                      onClick={() => {
                        onChoose(c, "new");
                      }}
                    >
                      {t("replace.useNew")}
                    </Button>
                    <Button
                      size="sm"
                      variant={c.keepInstalled ? "secondary" : "ghost"}
                      aria-pressed={c.keepInstalled}
                      disabled={busy}
                      onClick={() => {
                        onChoose(c, "keep");
                      }}
                    >
                      {t("replace.keepInstalled")}
                    </Button>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      </div>
    </NoteBox>
  );
}
