import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, CheckCircle2, Info, RefreshCw, XCircle } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import {
  api,
  type Check,
  type GameconfigPreview,
  type OrphanFolder,
  QK,
  type Severity,
} from "@/lib/api";
import { formatBytes } from "@/lib/format";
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
  const [orphans, setOrphans] = useState<{
    mode: "clean" | "remove";
    folders: OrphanFolder[];
  } | null>(null);
  const [cleaned, setCleaned] = useState(false);
  const [gc, setGc] = useState<{ mode: "raise" | "remove"; preview: GameconfigPreview } | null>(
    null,
  );
  const [gcDone, setGcDone] = useState<string | null>(null);
  const openGc = useMutation({
    mutationFn: async (mode: "raise" | "remove") => ({
      mode,
      preview: await api.gameconfigPreview(),
    }),
    onSuccess: (r) => {
      setGcDone(null);
      setGc(r);
    },
  });
  const applyGc = useMutation({
    mutationFn: (mode: "raise" | "remove") =>
      mode === "raise" ? api.gameconfigApply().then(String) : api.gameconfigRemove().then(() => ""),
    onSuccess: (v, mode) => {
      setGc(null);
      setGcDone(
        mode === "raise"
          ? t("doctor.gameconfig.installed", { value: v })
          : t("doctor.gameconfig.removed"),
      );
      refreshAll();
    },
  });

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

  const openOrphans = useMutation({
    mutationFn: async (mode: "clean" | "remove") => {
      const all = await api.doctorOrphans();
      return { mode, folders: all.filter((o) => o.empty === (mode === "clean")) };
    },
    onSuccess: (r) => {
      setCleaned(false);
      setOrphans(r);
    },
  });
  const clean = useMutation({
    mutationFn: (folders: string[]) => api.doctorCleanOrphans(folders),
    onSuccess: () => {
      setOrphans(null);
      setCleaned(true);
      refreshAll();
    },
  });

  const fixButton = (c: Check) => {
    switch (c.fix) {
      case "raiseGameconfig":
      case "removeGameconfig": {
        const mode = c.fix === "raiseGameconfig" ? "raise" : "remove";
        return (
          <Button
            size="sm"
            variant="secondary"
            disabled={openGc.isPending}
            onClick={() => {
              openGc.mutate(mode);
            }}
          >
            {t(`doctor.fix.${c.fix}`)}
          </Button>
        );
      }
      case "cleanEmptyFolders":
      case "removeOrphanFolders": {
        const mode = c.fix === "cleanEmptyFolders" ? "clean" : "remove";
        return (
          <Button
            size="sm"
            variant="secondary"
            disabled={openOrphans.isPending}
            onClick={() => {
              openOrphans.mutate(mode);
            }}
          >
            {t(`doctor.fix.${c.fix}`)}
          </Button>
        );
      }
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

  const error =
    report.error ??
    prepare.error ??
    ack.error ??
    openOrphans.error ??
    clean.error ??
    openGc.error ??
    applyGc.error;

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
      <Dialog
        open={orphans !== null}
        title={
          orphans?.mode === "remove"
            ? t("doctor.orphans.removeTitle")
            : t("doctor.orphans.cleanTitle")
        }
        onClose={() => {
          setOrphans(null);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                setOrphans(null);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant={orphans?.mode === "remove" ? "destructive" : "default"}
              disabled={clean.isPending || !orphans || orphans.folders.length === 0}
              onClick={() => {
                if (orphans) clean.mutate(orphans.folders.map((o) => o.folder));
              }}
            >
              {clean.isPending
                ? t("common.working")
                : orphans?.mode === "remove"
                  ? t("doctor.orphans.remove")
                  : t("doctor.orphans.clean")}
            </Button>
          </>
        }
      >
        <p className="text-sm">
          {orphans?.mode === "remove"
            ? t("doctor.orphans.removeText")
            : t("doctor.orphans.cleanText")}
        </p>
        <ul className="mt-3 space-y-1.5" data-testid="orphan-list">
          {orphans?.folders.map((o) => (
            <li key={o.folder} className="flex items-baseline justify-between gap-4 text-sm">
              <span className="font-mono text-xs break-all">{o.folder}</span>
              {!o.empty && (
                <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                  {t("doctor.orphans.files", { count: o.files, size: formatBytes(o.bytes) })}
                </span>
              )}
            </li>
          ))}
        </ul>
      </Dialog>
      {cleaned && (
        <p className="px-5 pb-4 text-sm text-success" role="status">
          {t("doctor.orphans.done")}
        </p>
      )}
      <Dialog
        open={gc !== null}
        title={
          gc?.mode === "remove"
            ? t("doctor.gameconfig.removeTitle")
            : t("doctor.gameconfig.raiseTitle")
        }
        onClose={() => {
          setGc(null);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                setGc(null);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              disabled={applyGc.isPending || (gc?.mode === "raise" && !gc.preview.sourceAvailable)}
              onClick={() => {
                if (gc) applyGc.mutate(gc.mode);
              }}
            >
              {applyGc.isPending
                ? t("common.working")
                : gc?.mode === "remove"
                  ? t("doctor.gameconfig.remove")
                  : t("doctor.gameconfig.raise", { value: gc?.preview.value ?? "" })}
            </Button>
          </>
        }
      >
        {gc?.mode === "raise" && (
          <div className="space-y-3 text-sm" data-testid="gameconfig-dialog">
            <p>
              {t("doctor.gameconfig.raiseText", {
                current: gc.preview.current ?? "—",
                value: gc.preview.value ?? "—",
              })}
            </p>
            {!gc.preview.sourceAvailable && (
              <p className="text-warning">{t("doctor.gameconfig.noSource")}</p>
            )}
            {gc.preview.others.length > 0 && (
              <>
                <p>{t("doctor.gameconfig.othersText")}</p>
                <ul className="space-y-1">
                  {gc.preview.others.map((o) => (
                    <li key={o.folder} className="flex justify-between gap-4">
                      <span>
                        {o.name ?? o.folder}{" "}
                        <span className="font-mono text-xs text-muted-foreground">{o.folder}</span>
                      </span>
                      <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                        {t("doctor.orphans.files", { count: o.files, size: formatBytes(o.bytes) })}
                      </span>
                    </li>
                  ))}
                </ul>
              </>
            )}
            <p className="text-muted-foreground">{t("doctor.gameconfig.undoText")}</p>
          </div>
        )}
        {gc?.mode === "remove" && (
          <p className="text-sm">
            {t("doctor.gameconfig.removeText", {
              disabled: gc.preview.installed?.disabled.join(", ") || "—",
            })}
          </p>
        )}
      </Dialog>
      {gcDone && (
        <p className="px-5 pb-4 text-sm text-success" role="status">
          {gcDone}
        </p>
      )}
    </Card>
  );
}
