import { useToasts } from "@/store/toast";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, CheckCircle2, Info, RefreshCw, XCircle } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { api, type Check, type OrphanFolder, QK, type Severity } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useErrorText } from "@/lib/useErrorText";
import { BACKUP_CARD_ID, STORE_CARD_ID } from "@/components/BackupLocationCard";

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
  const showToast = useToasts((s) => s.show);
  const report = useQuery({
    queryKey: QK.doctor,
    queryFn: async () => {
      const r = await api.doctorRun();
      // A75: ReShade was moved by itself during this run.
      if (r.reshadeFixed) showToast(t("doctor.reshadeFixed"));
      return r;
    },
    retry: false,
  });
  const [confirmPrepare, setConfirmPrepare] = useState(false);
  const [orphans, setOrphans] = useState<{
    mode: "clean" | "remove";
    folders: OrphanFolder[];
  } | null>(null);
  const [cleaned, setCleaned] = useState(false);
  const refreshAll = () => {
    for (const key of [QK.doctor, QK.systemInfo, QK.deps])
      void qc.invalidateQueries({ queryKey: key });
  };
  const ack = useMutation({ mutationFn: api.ackBuildChange, onSuccess: refreshAll });
  // The Enhanced ASI loader in a Legacy folder: aside (true) or back.
  const moveLoader = useMutation({
    mutationFn: (aside: boolean) =>
      aside ? api.enhancedLoaderAside() : api.enhancedLoaderRestore(),
    onSettled: refreshAll,
  });
  const openRuntime = useMutation({ mutationFn: api.runtimeOpenPage });
  const moveReShade = useMutation({ mutationFn: api.reshadeMoveToAsi, onSettled: refreshAll });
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

  /** Tooltip with the details of a plain line (A32: managed game limits). */
  const detailOf = (c: Check): string | undefined => {
    if (c.id !== "limits" || (c.code !== "managed" && c.code !== "managedPending"))
      return undefined;
    const main = t(
      c.code === "managed"
        ? "doctor.check.limits.managedDetail"
        : "doctor.check.limits.managedDetailPending",
      c.params,
    );
    const names = c.params.disabled ?? "";
    return names ? `${main} ${t("doctor.check.limits.managedDisabled", { names })}` : main;
  };

  const fixButton = (c: Check) => {
    switch (c.fix) {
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
      case "moveReShadeToAsi":
        return (
          <Button
            size="sm"
            variant="secondary"
            disabled={moveReShade.isPending}
            onClick={() => {
              moveReShade.mutate();
            }}
          >
            {t("doctor.fix.moveReShadeToAsi")}
          </Button>
        );
      case "putEnhancedLoaderAside":
      case "restoreEnhancedLoader": {
        const fix = c.fix;
        return (
          <Button
            size="sm"
            variant="secondary"
            disabled={moveLoader.isPending}
            onClick={() => {
              moveLoader.mutate(fix === "putEnhancedLoaderAside");
            }}
          >
            {t(`doctor.fix.${fix}`)}
          </Button>
        );
      }
      case "openVcRedistPage":
      case "openDotnetPage": {
        const which = c.fix === "openVcRedistPage" ? "vcRedist" : "dotnet48";
        return (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              openRuntime.mutate(which);
            }}
          >
            {t("deps.actions.openPage")}
          </Button>
        );
      }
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
      case "changeBackupLocation":
        return (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              document
                .getElementById(BACKUP_CARD_ID)
                ?.scrollIntoView({ behavior: "smooth", block: "center" });
            }}
          >
            {t("doctor.fix.changeBackupLocation")}
          </Button>
        );
      case "changeStoreLocation":
        return (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              document
                .getElementById(STORE_CARD_ID)
                ?.scrollIntoView({ behavior: "smooth", block: "center" });
            }}
          >
            {t("doctor.fix.changeStoreLocation")}
          </Button>
        );
      case "closeGame":
        return <span className="text-xs text-muted-foreground">{t("doctor.fix.closeGame")}</span>;
      default:
        return null;
    }
  };

  const error =
    moveLoader.error ??
    openRuntime.error ??
    report.error ??
    prepare.error ??
    ack.error ??
    openOrphans.error ??
    clean.error;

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
        {report.isPending && (
          <div role="status" aria-live="polite" data-testid="checks-loading">
            <p className="mb-2 text-sm text-muted-foreground">{t("doctor.checking")}</p>
            <ul className="space-y-3" aria-hidden>
              {[0, 1, 2, 3, 4].map((i) => (
                <li key={i} className="flex items-center gap-3">
                  <span className="size-4 animate-pulse rounded-full bg-muted" />
                  <span
                    className="h-3 animate-pulse rounded bg-muted"
                    style={{ width: `${String(40 + ((i * 17) % 45))}%` }}
                  />
                </li>
              ))}
            </ul>
          </div>
        )}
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
                  <span title={detailOf(c)}>{t(`doctor.check.${c.id}.${c.code}`, c.params)}</span>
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
    </Card>
  );
}
