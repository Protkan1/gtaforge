import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, CheckCircle2, Info, RefreshCw, XCircle } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { api, type Check, QK, type Severity } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

const ICON: Record<Severity, typeof Info> = {
  ok: CheckCircle2,
  info: Info,
  warning: AlertTriangle,
  error: XCircle,
};
const COLOR: Record<Severity, string> = {
  ok: "text-success",
  info: "text-muted-foreground",
  warning: "text-warning",
  error: "text-destructive",
};

export function ChecksPanel({ onOpenDependencies }: { onOpenDependencies: () => void }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const report = useQuery({ queryKey: QK.doctor, queryFn: api.doctorRun, retry: false });
  const [confirmPrepare, setConfirmPrepare] = useState(false);

  const refreshAll = () => {
    for (const key of [QK.doctor, QK.systemInfo, QK.deps])
      void qc.invalidateQueries({ queryKey: key });
  };
  const ack = useMutation({ mutationFn: api.ackBuildChange, onSuccess: refreshAll });
  const prepare = useMutation({
    mutationFn: api.prepareModsFolder,
    onSettled: () => {
      setConfirmPrepare(false);
      refreshAll();
    },
  });

  const fixButton = (c: Check) => {
    switch (c.fix) {
      case "openDependencies":
        return (
          <Button size="sm" variant="secondary" onClick={onOpenDependencies}>
            {t("doctor.fix.openDependencies")}
          </Button>
        );
      case "prepareModsFolder":
        return (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              setConfirmPrepare(true);
            }}
          >
            {t("doctor.fix.prepareModsFolder")}
          </Button>
        );
      case "acknowledgeBuildChange":
        return (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              ack.mutate();
            }}
          >
            {t("doctor.fix.acknowledgeBuildChange")}
          </Button>
        );
      case "closeGame":
        return <span className="text-xs text-muted-foreground">{t("doctor.fix.closeGame")}</span>;
      default:
        return null;
    }
  };

  const error = report.error ?? prepare.error ?? ack.error;

  return (
    <Card>
      <CardHeader>
        <div className="flex items-center justify-between">
          <CardTitle>{t("doctor.gameChecks")}</CardTitle>
          <Button size="sm" variant="ghost" onClick={refreshAll} disabled={report.isFetching}>
            <RefreshCw aria-hidden className={report.isFetching ? "animate-spin" : ""} />
            {t("common.refresh")}
          </Button>
        </div>
      </CardHeader>
      <CardContent>
        {report.data && !report.data.game && (
          <p className="text-sm text-muted-foreground">{t("doctor.game.none")}</p>
        )}
        <ul className="divide-y divide-border/60">
          {report.data?.checks.map((c) => {
            const Icon = ICON[c.severity];
            return (
              <li
                key={c.id}
                className="flex items-start justify-between gap-3 py-2.5"
                data-severity={c.severity}
              >
                <div className="flex items-start gap-2.5 text-sm">
                  <Icon
                    className={`mt-0.5 size-4 shrink-0 ${COLOR[c.severity]}`}
                    aria-label={c.severity}
                  />
                  <span>{t(`doctor.check.${c.id}.${c.code}`, c.params)}</span>
                </div>
                {fixButton(c)}
              </li>
            );
          })}
        </ul>
        {prepare.isSuccess && (
          <p className="mt-3 text-sm text-success">{t("doctor.prepareDone")}</p>
        )}
        {error && (
          <p role="alert" className="mt-3 text-sm text-destructive">
            {errorText(error)}
          </p>
        )}
      </CardContent>

      <Dialog
        open={confirmPrepare}
        title={t("doctor.fix.prepareModsFolder")}
        onClose={() => {
          setConfirmPrepare(false);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                setConfirmPrepare(false);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              onClick={() => {
                prepare.mutate();
              }}
              disabled={prepare.isPending}
            >
              {prepare.isPending ? t("common.working") : t("doctor.fix.prepareModsFolder")}
            </Button>
          </>
        }
      >
        {t("doctor.prepareConfirm")}
      </Dialog>
    </Card>
  );
}
