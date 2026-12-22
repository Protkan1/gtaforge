import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Loader2 } from "lucide-react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { api, QK } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";
import { useAppUpdate } from "@/store/appUpdate";

/** Settings → updates of GTAForge itself. */
export function AppUpdateCard() {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const settings = useQuery({ queryKey: QK.appUpdate, queryFn: api.appUpdateSettings });
  const { phase, update, check, download, setLater } = useAppUpdate();
  const setAuto = useMutation({
    mutationFn: api.appUpdateSetAuto,
    onSuccess: (s) => {
      qc.setQueryData(QK.appUpdate, s);
    },
  });
  // A finished question changed the time of the last one.
  useEffect(() => {
    if (phase !== "checking") void qc.invalidateQueries({ queryKey: QK.appUpdate });
  }, [phase, qc]);

  const s = settings.data;
  const auto = setAuto.isPending ? setAuto.variables : (s?.auto ?? true);
  const busy = phase === "checking" || phase === "downloading";
  const checked = s?.checkedAt
    ? new Date(s.checkedAt * 1000).toLocaleString(i18n.language, {
        dateStyle: "medium",
        timeStyle: "short",
      })
    : t("appUpdate.never");
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("appUpdate.card")}</CardTitle>
        <CardDescription>{t("appUpdate.cardHint")}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        <label className="inline-flex cursor-pointer items-center gap-3">
          <input
            type="checkbox"
            className="size-4 accent-primary"
            checked={auto}
            disabled={!s || setAuto.isPending}
            onChange={(e) => {
              setAuto.mutate(e.target.checked);
            }}
          />
          {t("appUpdate.auto")}
        </label>
        <dl className="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1">
          <dt className="text-muted-foreground">{t("appUpdate.installed")}</dt>
          <dd>{s?.version ?? "—"}</dd>
          <dt className="text-muted-foreground">{t("appUpdate.lastCheck")}</dt>
          <dd>{checked}</dd>
        </dl>
        <div className="flex flex-wrap items-center gap-3">
          <Button
            size="sm"
            variant="secondary"
            disabled={!s?.supported || busy || phase === "ready"}
            onClick={() => {
              void check(auto);
            }}
          >
            {t("appUpdate.check")}
          </Button>
          {s && !s.supported ? (
            <p className="text-muted-foreground">{t("appUpdate.unsupported")}</p>
          ) : (
            phase !== "idle" && (
              <p role="status" className="flex items-center gap-2">
                {busy && <Loader2 className="size-3.5 animate-spin" aria-hidden />}
                {t(`appUpdate.phase.${phase}`, { version: update?.version })}
              </p>
            )
          )}
          {phase === "found" && (
            <Button
              size="sm"
              onClick={() => {
                setLater(false);
                void download();
              }}
            >
              {t("appUpdate.download")}
            </Button>
          )}
          {phase === "ready" && (
            <Button
              size="sm"
              onClick={() => {
                setLater(false);
              }}
            >
              {t("appUpdate.show")}
            </Button>
          )}
        </div>
        {(settings.error ?? setAuto.error) && (
          <p role="alert" className="text-destructive">
            {errorText(settings.error ?? setAuto.error)}
          </p>
        )}
      </CardContent>
    </Card>
  );
}
