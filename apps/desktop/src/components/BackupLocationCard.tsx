import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderInput, HardDrive } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { api, QK, type BackupMovePlan, type BackupProgress } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useErrorText } from "@/lib/useErrorText";

export const BACKUP_CARD_ID = "backup-location";

/**
 * Where the backups are, and moving them to another folder (Doctor and
 * Settings). The move copies, verifies, then deletes the old copies; while
 * it runs, installing and removing are refused by the journal.
 */
export function BackupLocationCard() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const info = useQuery({ queryKey: QK.backups, queryFn: api.backupInfo, retry: false });
  const [plan, setPlan] = useState<BackupMovePlan | null>(null);
  const [progress, setProgress] = useState<BackupProgress | null>(null);
  const [done, setDone] = useState<string | null>(null);

  const pick = useMutation({
    mutationFn: (suggested?: string) =>
      suggested === undefined
        ? api.backupPickFolder(t("backups.pickTitle"))
        : api.backupPlanMove(suggested),
    onSuccess: (p) => {
      setDone(null);
      setPlan(p);
    },
  });
  const move = useMutation({
    mutationFn: (to: string) => api.backupMove(to),
    onMutate: () => {
      setProgress(null);
    },
    onSuccess: (next) => {
      setPlan(null);
      setDone(next.path);
      qc.setQueryData(QK.backups, next);
      void qc.invalidateQueries({ queryKey: QK.doctor });
    },
  });

  useEffect(() => {
    if (!move.isPending) return;
    let stop: (() => void) | undefined;
    let gone = false;
    void api.onBackupProgress(setProgress).then((u) => {
      if (gone) u();
      else stop = u;
    });
    return () => {
      gone = true;
      stop?.();
    };
  }, [move.isPending]);

  const i = info.data;
  const error = info.error ?? pick.error ?? move.error;

  return (
    <Card id={BACKUP_CARD_ID}>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <HardDrive className="size-4" aria-hidden />
          {t("backups.title")}
        </CardTitle>
        <CardDescription>{t("backups.hint")}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        {i && (
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
            <dt className="text-muted-foreground">{t("backups.where")}</dt>
            <dd className="break-all font-mono text-xs" data-testid="backup-path">
              {i.path}
              {!i.custom && (
                <span className="ml-2 font-sans text-muted-foreground">{t("backups.default")}</span>
              )}
            </dd>
            <dt className="text-muted-foreground">{t("backups.size")}</dt>
            <dd>{t("backups.sizeValue", { size: formatBytes(i.bytes), count: i.files })}</dd>
            <dt className="text-muted-foreground">{t("backups.free")}</dt>
            <dd>{i.free === null ? "—" : formatBytes(i.free)}</dd>
          </dl>
        )}
        {i?.suggestion && (
          <div
            className="flex flex-wrap items-center gap-3 rounded-md border border-warning/40 bg-warning/10 p-3 text-warning"
            role="note"
          >
            <span className="flex-1">{t("backups.suggestion", { path: i.suggestion })}</span>
            <Button
              size="sm"
              variant="secondary"
              disabled={pick.isPending || move.isPending}
              onClick={() => {
                if (i.suggestion) pick.mutate(i.suggestion);
              }}
            >
              {t("backups.useSuggestion")}
            </Button>
          </div>
        )}
        <Button
          variant="secondary"
          disabled={!i || i.moving || pick.isPending || move.isPending}
          onClick={() => {
            pick.mutate(undefined);
          }}
        >
          <FolderInput aria-hidden />
          {t("backups.change")}
        </Button>
        {i?.moving && !move.isPending && (
          <p className="text-warning" role="status">
            {t("backups.interrupted")}
          </p>
        )}
        {done && (
          <p className="text-success" role="status">
            {t("backups.moved", { path: done })}
          </p>
        )}
        {error && (
          <p className="text-destructive" role="alert">
            {errorText(error)}
          </p>
        )}
      </CardContent>
      <Dialog
        open={plan !== null}
        title={t("backups.confirmTitle")}
        onClose={() => {
          if (!move.isPending) setPlan(null);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              disabled={move.isPending}
              onClick={() => {
                setPlan(null);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              disabled={move.isPending}
              onClick={() => {
                if (plan) move.mutate(plan.to);
              }}
            >
              {move.isPending ? t("common.working") : t("backups.confirm")}
            </Button>
          </>
        }
      >
        {plan && (
          <div className="space-y-2" data-testid="backup-move-dialog">
            <p>{t("backups.confirmText", { count: plan.files, size: formatBytes(plan.bytes) })}</p>
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
              <dt className="text-muted-foreground">{t("backups.from")}</dt>
              <dd className="break-all font-mono text-xs">{plan.from}</dd>
              <dt className="text-muted-foreground">{t("backups.to")}</dt>
              <dd className="break-all font-mono text-xs">{plan.to}</dd>
              <dt className="text-muted-foreground">{t("backups.freeThere")}</dt>
              <dd>{plan.free === null ? "—" : formatBytes(plan.free)}</dd>
            </dl>
            <p className="text-muted-foreground">{t("backups.safety")}</p>
            {move.isPending && (
              <div role="status" aria-live="polite" className="space-y-1">
                <div className="h-1.5 overflow-hidden rounded bg-muted">
                  <div
                    className="h-full bg-primary transition-[width]"
                    style={{
                      width: progress
                        ? `${String(Math.round((progress.done / Math.max(progress.total, 1)) * 100))}%`
                        : "0%",
                    }}
                  />
                </div>
                <p className="text-xs text-muted-foreground">
                  {t("backups.progress", {
                    done: progress?.done ?? 0,
                    total: progress?.total ?? plan.files,
                  })}
                </p>
              </div>
            )}
          </div>
        )}
      </Dialog>
    </Card>
  );
}
