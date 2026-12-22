import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, FolderInput, HardDrive } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { BackupCleanup } from "@/components/BackupCleanup";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { api, QK, type BackupMovePlan, type BackupProgress, type FolderWhich } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useErrorText } from "@/lib/useErrorText";

export const BACKUP_CARD_ID = "backup-location";
/** The mod store's card (A46). */
export const STORE_CARD_ID = "store-location";

/**
 * Where the backups (or the mod store, `which="store"`, A46) are, and
 * moving them to another folder (Doctor and Settings). The move copies,
 * verifies, then deletes the old copies; while it runs, installing and
 * removing are refused by the journal.
 */
export function BackupLocationCard({ which = "backups" }: { which?: FolderWhich }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  // i18n namespace and query key of this folder.
  const ns = which === "store" ? "store" : "backups";
  const key = which === "store" ? QK.store : QK.backups;
  const cardId = which === "store" ? STORE_CARD_ID : BACKUP_CARD_ID;
  const info = useQuery({
    queryKey: key,
    queryFn: () => api.backupInfo(which),
    retry: false,
  });
  const [plan, setPlan] = useState<BackupMovePlan | null>(null);
  const [progress, setProgress] = useState<BackupProgress | null>(null);
  const [done, setDone] = useState<string | null>(null);

  const pick = useMutation({
    mutationFn: (suggested?: string) =>
      suggested === undefined
        ? api.backupPickFolder(t(`${ns}.pickTitle`), which)
        : api.backupPlanMove(suggested, which),
    onSuccess: (p) => {
      setDone(null);
      setPlan(p);
    },
  });
  const move = useMutation({
    mutationFn: (to: string) => api.backupMove(to, which),
    onMutate: () => {
      setProgress(null);
    },
    onSuccess: (next) => {
      setPlan(null);
      setDone(next.path);
      qc.setQueryData(key, next);
      void qc.invalidateQueries({ queryKey: QK.doctor });
    },
  });

  useEffect(() => {
    if (!move.isPending) return;
    let stop: (() => void) | undefined;
    let gone = false;
    void api
      .onBackupProgress((p) => {
        if (p.which === which) setProgress(p);
      })
      .then((u) => {
        if (gone) u();
        else stop = u;
      });
    return () => {
      gone = true;
      stop?.();
    };
  }, [move.isPending, which]);

  // Opened from a link to this card (`/settings#store-location`).
  useEffect(() => {
    if (window.location.hash === `#${cardId}`) {
      document.getElementById(cardId)?.scrollIntoView({ block: "center" });
    }
  }, [cardId]);

  const i = info.data;
  const error = info.error ?? pick.error ?? move.error;
  const Icon = which === "store" ? Archive : HardDrive;

  return (
    <Card id={cardId} data-testid={`${which}-card`}>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Icon className="size-4" aria-hidden />
          {t(`${ns}.title`)}
        </CardTitle>
        <CardDescription>{t(`${ns}.hint`)}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-3 text-sm">
        {i && (
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
            <dt className="text-muted-foreground">{t(`${ns}.where`)}</dt>
            <dd className="break-all font-mono text-xs" data-testid={`${which}-path`}>
              {i.path}
              {!i.custom && (
                <span className="ml-2 font-sans text-muted-foreground">{t(`${ns}.default`)}</span>
              )}
            </dd>
            <dt className="text-muted-foreground">{t(`${ns}.size`)}</dt>
            <dd>{t(`${ns}.sizeValue`, { size: formatBytes(i.bytes), count: i.files })}</dd>
            <dt className="text-muted-foreground">{t(`${ns}.free`)}</dt>
            <dd>{i.free === null ? "—" : formatBytes(i.free)}</dd>
          </dl>
        )}
        {i?.suggestion && (
          <div
            className="flex flex-wrap items-center gap-3 rounded-md border border-warning/40 bg-warning/10 p-3 text-warning"
            role="note"
          >
            <span className="flex-1">{t(`${ns}.suggestion`, { path: i.suggestion })}</span>
            <Button
              size="sm"
              variant="secondary"
              disabled={pick.isPending || move.isPending}
              onClick={() => {
                if (i.suggestion) pick.mutate(i.suggestion);
              }}
            >
              {t(`${ns}.useSuggestion`)}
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
          {t(`${ns}.change`)}
        </Button>
        {which === "backups" && <BackupCleanup disabled={!i || i.moving || move.isPending} />}
        {i?.moving && !move.isPending && (
          <p className="text-warning" role="status">
            {t(`${ns}.interrupted`)}
          </p>
        )}
        {done && (
          <p className="text-success" role="status">
            {t(`${ns}.moved`, { path: done })}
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
        title={t(`${ns}.confirmTitle`)}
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
              {move.isPending ? t("common.working") : t(`${ns}.confirm`)}
            </Button>
          </>
        }
      >
        {plan && (
          <div className="space-y-2" data-testid={`${which}-move-dialog`}>
            <p>{t(`${ns}.confirmText`, { count: plan.files, size: formatBytes(plan.bytes) })}</p>
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
              <dt className="text-muted-foreground">{t(`${ns}.from`)}</dt>
              <dd className="break-all font-mono text-xs">{plan.from}</dd>
              <dt className="text-muted-foreground">{t(`${ns}.to`)}</dt>
              <dd className="break-all font-mono text-xs">{plan.to}</dd>
              <dt className="text-muted-foreground">{t(`${ns}.freeThere`)}</dt>
              <dd>{plan.free === null ? "—" : formatBytes(plan.free)}</dd>
            </dl>
            <p className="text-muted-foreground">{t(`${ns}.safety`)}</p>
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
                  {t(`${ns}.progress`, {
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
