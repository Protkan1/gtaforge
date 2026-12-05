import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { api, QK, type InstalledReplace } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

/**
 * Garage section (M5a): every base-game model GTAForge's mods replace, the
 * mod the game uses, and "make winner" for the others.
 */
export function ReplacedFiles() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const list = useQuery({ queryKey: QK.replaced, queryFn: api.modsReplaced, retry: false });
  const [message, setMessage] = useState<string | null>(null);
  const win = useMutation({
    mutationFn: (p: InstalledReplace) => api.modsReplaceWinner(p.modId, p.partIndex),
    onSuccess: (_r, p) => {
      setMessage(t("replace.winnerSet", { model: p.model, name: p.modName }));
      void qc.invalidateQueries({ queryKey: QK.replaced });
    },
  });
  const models = list.data ?? [];
  if (models.length === 0) return null;
  return (
    <section className="mt-6 space-y-3" data-testid="replaced-files">
      <div>
        <h2 className="text-base font-medium">{t("replace.replacedTitle")}</h2>
        <p className="text-sm text-muted-foreground">{t("replace.replacedText")}</p>
      </div>
      {message && (
        <p className="text-sm text-success" role="status">
          {message}
        </p>
      )}
      {win.error && (
        <p role="alert" className="text-sm text-destructive">
          {errorText(win.error)}
        </p>
      )}
      <ul className="space-y-2">
        {models.map((m) => (
          <li key={`${m.category}:${m.model}`} className="rounded-md bg-raised p-3 text-sm">
            <p>
              <span className="font-mono">{m.model}</span>
              {" · "}
              {t(`replace.category.${m.category}`)}
            </p>
            <ul className="mt-2 space-y-1">
              {[...m.parts].reverse().map((p, i) => (
                <li
                  key={`${p.modId}#${String(p.partIndex)}`}
                  className="flex items-center justify-between gap-3"
                >
                  <span className={i === 0 ? "" : "text-muted-foreground"}>{p.modName}</span>
                  {i === 0 ? (
                    <span className="text-xs text-success">{t("replace.winner")}</span>
                  ) : (
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={win.isPending}
                      onClick={() => {
                        setMessage(null);
                        win.mutate(p);
                      }}
                    >
                      {t("replace.makeWinner")}
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          </li>
        ))}
      </ul>
    </section>
  );
}
