import { useMutation, useQueryClient } from "@tanstack/react-query";
import { History, RotateCcw } from "lucide-react";
import { AnimatePresence } from "motion/react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { RemovalOverlay } from "@/components/RemovalOverlay";
import { api, QK, type RollbackPreview } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";
import { useRemoveProgress } from "@/lib/useRemoveProgress";
import { clearFinished } from "@/store/installSession";

/** Settings → Geri Al: undo the last install, or reset to a clean state. */
export function RollbackCard() {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const [open, setOpen] = useState<{ mode: "last" | "all"; preview: RollbackPreview } | null>(null);
  const [withDeps, setWithDeps] = useState(true);
  const [message, setMessage] = useState<string | null>(null);

  const refresh = () => {
    for (const key of [QK.installed, QK.doctor, QK.deps, QK.systemInfo])
      void qc.invalidateQueries({ queryKey: key });
  };
  const preview = useMutation({
    mutationFn: async (mode: "last" | "all") => ({ mode, preview: await api.rollbackPreview() }),
    onSuccess: (r) => {
      setMessage(null);
      setOpen(r);
    },
  });
  const run = useMutation({
    mutationFn: async (mode: "last" | "all") =>
      mode === "last"
        ? t("rollback.lastDone", { count: await api.rollbackLast() })
        : api
            .rollbackAll(withDeps)
            .then((o) =>
              [
                t("rollback.allDone", { mods: o.mods, deps: o.deps, folders: o.folders }),
                o.disabled > 0 ? t("rollback.allDoneDisabled", { count: o.disabled }) : "",
                o.gameconfig ? t("rollback.allDoneGameconfig") : "",
              ]
                .filter(Boolean)
                .join(" "),
            ),
    onSuccess: (text) => {
      clearFinished();
      setOpen(null);
      setMessage(text);
      refresh();
    },
  });
  const removing = useRemoveProgress(run.isPending);
  const p = open?.preview;
  const nothing =
    open?.mode === "last"
      ? p?.last.length === 0
      : p !== undefined &&
        p.all.length === 0 &&
        !p.gameconfig &&
        p.deps.length === 0 &&
        p.orphans.length === 0;
  const error = preview.error ?? run.error;

  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("settings.rollback")}</CardTitle>
        <CardDescription>{t("settings.rollbackHint")}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        <div>
          <Button
            variant="secondary"
            disabled={preview.isPending}
            onClick={() => {
              preview.mutate("last");
            }}
          >
            <History aria-hidden />
            {t("rollback.last")}
          </Button>
        </div>
        <div className="mt-5 flex flex-wrap items-center gap-3 rounded-md border border-destructive/40 bg-destructive/5 p-3">
          <Button
            variant="outline"
            className="border-destructive text-destructive hover:bg-destructive/15 hover:text-destructive"
            disabled={preview.isPending}
            onClick={() => {
              preview.mutate("all");
            }}
          >
            <RotateCcw aria-hidden />
            {t("rollback.all")}
          </Button>
          <p className="text-xs text-muted-foreground">{t("rollback.danger")}</p>
        </div>
        {message && (
          <p className="text-sm text-success" role="status">
            {message}
          </p>
        )}
        {error && (
          <p className="text-sm text-destructive" role="alert">
            {errorText(error)}
          </p>
        )}
      </CardContent>
      <AnimatePresence>
        {run.isPending && (
          <RemovalOverlay
            progress={removing}
            title={run.variables === "all" ? t("removal.all") : t("removal.last")}
          />
        )}
      </AnimatePresence>
      <Dialog
        open={open !== null && !run.isPending}
        title={open?.mode === "last" ? t("rollback.lastTitle") : t("rollback.allTitle")}
        onClose={() => {
          setOpen(null);
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                setOpen(null);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              variant={open?.mode === "all" ? "destructive" : "default"}
              disabled={run.isPending || nothing}
              onClick={() => {
                if (open) run.mutate(open.mode);
              }}
            >
              {run.isPending
                ? t("common.working")
                : open?.mode === "last"
                  ? t("rollback.lastConfirm")
                  : t("rollback.allConfirm")}
            </Button>
          </>
        }
      >
        <div className="space-y-3 text-sm" data-testid="rollback-dialog">
          {nothing && <p className="text-muted-foreground">{t("rollback.nothing")}</p>}
          {open?.mode === "last" && p && p.last.length > 0 && (
            <>
              <p>
                {t("rollback.lastText", {
                  date: p.lastAt ? new Date(p.lastAt * 1000).toLocaleString(i18n.language) : "—",
                })}
              </p>
              <ul className="list-disc space-y-0.5 pl-5">
                {p.last.map((m) => (
                  <li key={m.id}>{m.name}</li>
                ))}
              </ul>
            </>
          )}
          {open?.mode === "all" && p && !nothing && (
            <>
              <p>{t("rollback.allText")}</p>
              <ul className="list-disc space-y-0.5 pl-5">
                {p.all.length > 0 && <li>{t("rollback.mods", { count: p.all.length })}</li>}
                {p.gameconfig && (
                  <li>
                    {t("rollback.gameconfig", {
                      disabled:
                        p.gameconfig.disabled.map((d) => d.name ?? d.folder).join(", ") || "—",
                    })}
                  </li>
                )}
                {p.orphans.length > 0 && (
                  <li>{t("rollback.orphans", { folders: p.orphans.join(", ") })}</li>
                )}
              </ul>
              {p.deps.length > 0 && (
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    className="size-4 accent-primary"
                    checked={withDeps}
                    onChange={(e) => {
                      setWithDeps(e.target.checked);
                    }}
                  />
                  {t("rollback.deps", { names: p.deps.join(", ") })}
                </label>
              )}
              <p className="text-muted-foreground">{t("rollback.journal")}</p>
            </>
          )}
        </div>
      </Dialog>
    </Card>
  );
}
