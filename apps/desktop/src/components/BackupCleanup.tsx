import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { NoteBox } from "@/components/ui/note";
import { api, QK, type BackupCleanup as Cleanup } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useErrorText } from "@/lib/useErrorText";

/** Release blocker 38: deletes backups nothing needs any more. Nothing goes
 * before the user has seen what, how much, and that it is final. */
export function BackupCleanup({ disabled }: { disabled: boolean }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const [ask, setAsk] = useState<Cleanup | null>(null);
  const plan = useMutation({
    mutationFn: () => api.backupCleanupPlan(),
    onSuccess: (p) => {
      if (p.files > 0) setAsk(p);
    },
  });
  const run = useMutation({
    mutationFn: (p: Cleanup) => api.backupCleanupRun(p.files, p.bytes),
    onSettled: () => {
      setAsk(null);
      for (const key of [QK.backups, QK.doctor, QK.diskUsage])
        void qc.invalidateQueries({ queryKey: key });
    },
  });
  const close = () => {
    if (!run.isPending) setAsk(null);
  };
  const error = plan.error ?? run.error;
  return (
    <>
      <Button
        variant="secondary"
        disabled={disabled || plan.isPending || run.isPending}
        onClick={() => {
          run.reset();
          plan.mutate();
        }}
      >
        <Trash2 aria-hidden />
        {t(plan.isPending ? "cleanup.checking" : "cleanup.button")}
      </Button>
      {plan.data?.files === 0 && !run.data && (
        <p className="text-muted-foreground" role="status">
          {t("cleanup.nothing")}
        </p>
      )}
      {run.data && (
        <p className="text-success" role="status">
          {t("cleanup.done", { size: formatBytes(run.data.bytes), count: run.data.files })}
        </p>
      )}
      {error && (
        <p className="text-destructive" role="alert">
          {errorText(error)}
        </p>
      )}
      <Dialog
        open={ask !== null}
        title={t("cleanup.title")}
        onClose={close}
        footer={
          <>
            <Button variant="ghost" disabled={run.isPending} onClick={close}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="destructive"
              disabled={run.isPending}
              onClick={() => {
                if (ask) run.mutate(ask);
              }}
            >
              {run.isPending
                ? t("cleanup.working")
                : t("cleanup.confirm", { size: formatBytes(ask?.bytes ?? 0) })}
            </Button>
          </>
        }
      >
        {ask && (
          <div className="space-y-3 text-sm" data-testid="cleanup-dialog">
            <p className="font-medium">
              {t("cleanup.frees", { size: formatBytes(ask.bytes), count: ask.files })}
            </p>
            <div>
              <p>{t("cleanup.goes")}</p>
              <ul className="list-disc pl-5">
                <li>{t("cleanup.goesRemoved")}</li>
                <li>{t("cleanup.goesPacks")}</li>
              </ul>
            </div>
            <p>{t("cleanup.stays", { size: formatBytes(ask.keptBytes), count: ask.keptFiles })}</p>
            <NoteBox level="warning">{t("cleanup.final")}</NoteBox>
          </div>
        )}
      </Dialog>
    </>
  );
}
