import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Download, ExternalLink, FileUp, FolderOpen, ShieldCheck, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Badge, type BadgeProps } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import {
  api,
  type DepState,
  type DepStatus,
  type DownloadProgress,
  isCommandError,
  type Preview,
  QK,
} from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

const STATE_VARIANT: Record<DepState, NonNullable<BadgeProps["variant"]>> = {
  installed: "success",
  missing: "destructive",
  outdated: "warning",
  incompatible: "destructive",
  unverified: "warning",
};

function DependencyRow({
  dep,
  guided,
  busy,
  progress,
  onDownload,
  onPage,
  onPick,
  onUninstall,
  onOpenFolder,
}: {
  dep: DepStatus;
  guided: boolean;
  busy: boolean;
  progress: DownloadProgress | undefined;
  onDownload: () => void;
  onPage: () => void;
  onPick: () => void;
  onUninstall: () => void;
  onOpenFolder: () => void;
}) {
  const { t } = useTranslation();
  // Installed and current (or provided by GTAForge): no download / file
  // buttons, only "Kaldır" when GTAForge installed it.
  const present = dep.state === "installed" || dep.state === "unverified";
  const pct =
    progress?.total != null && progress.total > 0
      ? `${String(Math.round((progress.received / progress.total) * 100))}%`
      : `${String(Math.round((progress?.received ?? 0) / 1024))} KB`;
  return (
    <li className="space-y-2 py-4" data-dep={dep.id} data-state={dep.state}>
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-medium">{dep.name}</span>
        <Badge variant={dep.requirement === "required" ? "default" : "outline"}>
          {t(`deps.${dep.requirement}`)}
        </Badge>
        <Badge variant={STATE_VARIANT[dep.state]}>{t(`deps.state.${dep.state}`)}</Badge>
        {dep.installedByGtaforge && <Badge variant="outline">{t("deps.byGtaforge")}</Badge>}
      </div>
      <p className="text-sm text-muted-foreground">{t(`deps.purpose.${dep.id}`)}</p>
      {(dep.id === "ragepluginhook" || dep.id === "lspdfr") && (
        <p className="text-xs text-muted-foreground" data-testid={`battleye-${dep.id}`}>
          {t("deps.battleyeNote")}
        </p>
      )}
      {dep.id === "els" && (
        <p className="text-xs text-warning" data-testid="els-note">
          {t("deps.elsNote")}
        </p>
      )}
      {dep.privacyNote && (
        <p className="text-xs text-muted-foreground" data-testid={`privacy-${dep.id}`}>
          {t(`deps.privacy.${dep.id}`)}
        </p>
      )}
      {dep.reasons.map((r) => (
        <p
          key={r}
          className={
            dep.state === "installed" ? "text-xs text-muted-foreground" : "text-xs text-warning"
          }
        >
          {t(`deps.reason.${r}`)}
        </p>
      ))}
      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-0.5 text-xs">
        {dep.installedVersion && (
          <>
            <dt className="text-muted-foreground">{t("deps.installedVersion")}</dt>
            <dd className="tabular-nums">{dep.installedVersion}</dd>
          </>
        )}
        {dep.latestVersion && (
          <>
            <dt className="text-muted-foreground">{t("deps.latestVersion")}</dt>
            <dd className="font-mono">{dep.latestVersion}</dd>
          </>
        )}
        {dep.detectedFiles.length > 0 && (
          <>
            <dt className="text-muted-foreground">{t("deps.detected")}</dt>
            <dd className="font-mono">{dep.detectedFiles.join(", ")}</dd>
          </>
        )}
      </dl>
      {progress && (
        <p className="text-xs text-muted-foreground">{t("deps.downloading", { percent: pct })}</p>
      )}
      {dep.manualGuide && dep.state !== "installed" && (
        <div
          className="rounded-md border border-border/60 p-3 text-xs"
          data-testid={`guide-${dep.id}`}
        >
          <p className="mb-1 font-medium">{t("deps.guide.title")}</p>
          <ol className="list-decimal space-y-0.5 pl-4">
            {[1, 2, 3, 4].map((n) => (
              <li key={n}>{t(`deps.guide.${dep.id}.step${String(n)}`)}</li>
            ))}
          </ol>
        </div>
      )}
      {dep.dropInstall && !present && !dep.manualGuide && !guided && (
        <p className="text-xs" data-testid={`drop-${dep.id}`}>
          {t("deps.dropHint")}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        {dep.canDownload && !present && (
          <Button size="sm" onClick={onDownload} disabled={busy}>
            <Download aria-hidden />
            {dep.state === "outdated" ? t("deps.actions.update") : t("deps.actions.download")}
          </Button>
        )}
        <Button size="sm" variant="outline" onClick={onPage} disabled={busy}>
          <ExternalLink aria-hidden />
          {t("deps.actions.openPage")}
        </Button>
        {dep.dropInstall && !present && !guided && (
          <Button asChild size="sm" variant="secondary">
            <Link to="/">{t("deps.toInstall")}</Link>
          </Button>
        )}
        {dep.manualGuide && (
          <Button size="sm" variant="secondary" onClick={onOpenFolder} disabled={busy}>
            <FolderOpen aria-hidden />
            {t("deps.guide.openFolder")}
          </Button>
        )}
        {dep.canInstallFromFile && !present && (
          <Button size="sm" variant="secondary" onClick={onPick} disabled={busy}>
            <FileUp aria-hidden />
            {t("deps.actions.pickFile")}
          </Button>
        )}
        {dep.canUninstall && (
          <Button size="sm" variant="ghost" onClick={onUninstall} disabled={busy}>
            <Trash2 aria-hidden />
            {t("deps.actions.uninstall")}
          </Button>
        )}
      </div>
    </li>
  );
}

/** `only`: one dependency, as a step of the first-run guide (which takes
 * dropped files itself, so the link to the Install page goes). */
export function DependenciesPanel({ only }: { only?: string }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const deps = useQuery({ queryKey: QK.deps, queryFn: api.depsStatus, retry: false });
  const [pending, setPending] = useState<Preview | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [progress, setProgress] = useState<Record<string, DownloadProgress>>({});

  useEffect(() => {
    const un = api.onDownloadProgress((p) => {
      setProgress((prev) => ({ ...prev, [p.id]: p }));
    });
    return () => {
      void un.then((f) => {
        f();
      });
    };
  }, []);

  const shown = deps.data?.filter((d) => only === undefined || d.id === only);
  const nameOf = (id: string) => deps.data?.find((d) => d.id === id)?.name ?? id;
  const refresh = () => {
    for (const key of [QK.deps, QK.doctor, QK.firstRun])
      void qc.invalidateQueries({ queryKey: key });
  };

  const openPage = useMutation({ mutationFn: (id: string) => api.depsOpenPage(id) });
  const openFolder = useMutation({ mutationFn: () => api.openGameFolder() });
  const download = useMutation({
    mutationFn: (id: string) => api.depsDownload(id),
    onSuccess: (p) => {
      setPending(p);
    },
    onError: (e, id) => {
      // The source refused the direct download: fall back to the official page.
      if (isCommandError(e) && (e.code === "E_DL_HOTLINK" || e.code === "E_NO_DIRECT_DOWNLOAD")) {
        openPage.mutate(id);
      }
    },
    onSettled: (_d, _e, id) => {
      setProgress((prev) => Object.fromEntries(Object.entries(prev).filter(([k]) => k !== id)));
    },
  });
  const pick = useMutation({
    mutationFn: (id: string) => api.depsPickFile(id),
    onSuccess: (p) => {
      if (p) setPending(p);
    },
  });
  const confirm = useMutation({
    mutationFn: (id: string) => api.depsConfirmInstall(id),
    onSuccess: (out, id) => {
      setPending(null);
      setMessage(
        t(out.launchedInstaller ? "deps.done.launched" : "deps.done.installed", {
          name: nameOf(id),
        }),
      );
      refresh();
    },
  });
  const uninstall = useMutation({
    mutationFn: (id: string) => api.depsUninstall(id),
    onSuccess: (_tx, id) => {
      setMessage(t("deps.done.uninstalled", { name: nameOf(id) }));
      refresh();
    },
  });

  const cancel = () => {
    if (pending) void api.depsCancel(pending.depId);
    setPending(null);
  };

  const busy = download.isPending || pick.isPending || confirm.isPending || uninstall.isPending;
  const error =
    deps.error ??
    download.error ??
    pick.error ??
    confirm.error ??
    uninstall.error ??
    openPage.error ??
    openFolder.error;
  const noGame = isCommandError(deps.error) && deps.error.code === "E_NO_GAME";

  return (
    <Card>
      {only === undefined && (
        <CardHeader>
          <CardTitle>{t("doctor.tabs.deps")}</CardTitle>
          <CardDescription>{t("deps.description")}</CardDescription>
        </CardHeader>
      )}
      <CardContent>
        {noGame ? (
          <p className="text-sm text-muted-foreground">{t("deps.noGame")}</p>
        ) : (
          <ul className="divide-y divide-border/60">
            {shown?.map((d) => (
              <DependencyRow
                guided={only !== undefined}
                key={d.id}
                dep={d}
                busy={busy}
                progress={progress[d.id]}
                onDownload={() => {
                  setMessage(null);
                  download.mutate(d.id);
                }}
                onPage={() => {
                  openPage.mutate(d.id);
                }}
                onPick={() => {
                  setMessage(null);
                  pick.mutate(d.id);
                }}
                onUninstall={() => {
                  setMessage(null);
                  uninstall.mutate(d.id);
                }}
                onOpenFolder={() => {
                  openFolder.mutate();
                }}
              />
            ))}
          </ul>
        )}
        {message && <p className="mt-3 text-sm text-success">{message}</p>}
        {error && !noGame && (
          <p role="alert" className="mt-3 text-sm text-destructive">
            {errorText(error)}
          </p>
        )}
        {download.isError && download.variables === "gameconfig-lml" && (
          <p className="mt-1 text-sm">{t("deps.gameconfig.fallback")}</p>
        )}
      </CardContent>

      <Dialog
        open={pending !== null}
        title={t("deps.confirm.title", {
          name: pending ? nameOf(pending.depId) : "",
          version: pending?.version ?? "",
        })}
        onClose={cancel}
        footer={
          <>
            <Button variant="ghost" onClick={cancel}>
              {t("common.cancel")}
            </Button>
            <Button
              onClick={() => {
                if (pending) confirm.mutate(pending.depId);
              }}
              disabled={confirm.isPending}
            >
              {confirm.isPending
                ? t("common.working")
                : pending?.runsInstaller
                  ? t("deps.confirm.launch")
                  : t("deps.confirm.install")}
            </Button>
          </>
        }
      >
        {pending && (
          <div className="space-y-3">
            <p className="flex items-center gap-2 text-success">
              <ShieldCheck className="size-4" aria-hidden />
              {t("deps.confirm.verified")}
            </p>
            <p className="font-mono text-[10px] break-all text-muted-foreground">
              sha256 {pending.sha256}
            </p>
            {pending.runsInstaller ? (
              <p>{t("deps.confirm.runsInstaller")}</p>
            ) : (
              <ul className="space-y-1">
                {pending.items.map((i) => (
                  <li key={i.path} className="text-xs">
                    <span className="font-mono">{i.path}</span>{" "}
                    <span className={i.replaces ? "text-warning" : "text-muted-foreground"}>
                      {i.replaces ? t("deps.confirm.replaces") : t("deps.confirm.creates")}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </Dialog>
    </Card>
  );
}
