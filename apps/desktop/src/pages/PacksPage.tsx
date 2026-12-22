import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, Package, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { PackExportButton } from "@/components/PackExport";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/ui/button";
import { NoteBox } from "@/components/ui/note";
import { api, QK, type ListedPack } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";
import { useFileDrop } from "@/lib/useFileDrop";
import { isPack, useOpenPack } from "@/lib/useOpenPack";
import { cn } from "@/lib/utils";
import { useInstallSession } from "@/store/installSession";

/** Release blocker 45: the packs made or opened on this PC. Making and
 * opening are the M7a flows; an opened pack is shown on the Install page. */
export function PacksPage() {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const [hint, setHint] = useState(false);
  const list = useQuery({ queryKey: QK.packs, queryFn: api.packsList, retry: false });
  const open = useOpenPack(() => {
    void navigate("/");
  });
  const pick = useMutation({
    mutationFn: () => api.packPick(),
    onSuccess: (path) => {
      if (path) open.mutate(path);
    },
  });
  const forget = useMutation({
    mutationFn: (path: string) => api.packsForget(path),
    onSettled: () => qc.invalidateQueries({ queryKey: QK.packs }),
  });
  const reveal = useMutation({
    mutationFn: (path: string) => api.packReveal(path),
    onError: () => qc.invalidateQueries({ queryKey: QK.packs }),
  });
  // A running analysis or install keeps the pack it started with.
  const working = useInstallSession((s) => s.analyzing || s.installing);
  const busy = working || open.isPending || pick.isPending;
  const start = (path: string) => {
    setHint(false);
    reveal.reset();
    open.mutate(path);
  };
  const { dragging } = useFileDrop((paths) => {
    const [first] = paths;
    if (first && paths.length === 1 && isPack(first)) start(first);
    else setHint(true);
  }, busy);
  const error = open.error ?? pick.error ?? forget.error ?? reveal.error;

  const row = (p: ListedPack) => {
    const date = new Date(p.at * 1000).toLocaleDateString(i18n.language);
    return (
      <li
        key={p.path}
        data-testid="pack-row"
        className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3"
      >
        <div className="min-w-0 space-y-1">
          <p className="font-medium">{p.name}</p>
          <p className="text-xs text-muted-foreground">
            {t("packs.mods", { count: p.mods })} ·{" "}
            {t(p.created ? "packs.created" : "packs.opened", { date })}
          </p>
          {p.file === "ok" && p.installed !== null ? (
            <p className="text-xs">
              {p.installed >= p.mods
                ? t("packs.complete")
                : t("packs.counts", { installed: p.installed, missing: p.mods - p.installed })}
            </p>
          ) : (
            <p className="text-xs text-warning">{t(`packs.file.${p.file}`)}</p>
          )}
        </div>
        <div className="flex flex-wrap gap-2">
          {p.file === "ok" && (
            <Button
              size="sm"
              disabled={busy}
              onClick={() => {
                start(p.path);
              }}
            >
              {t("packs.open")}
            </Button>
          )}
          {p.file !== "missing" && (
            <Button
              size="sm"
              variant="secondary"
              onClick={() => {
                reveal.mutate(p.path);
              }}
            >
              <FolderOpen aria-hidden />
              {t("packs.reveal")}
            </Button>
          )}
          <Button
            size="sm"
            variant="ghost"
            title={t("packs.forgetHint")}
            disabled={forget.isPending}
            onClick={() => {
              forget.mutate(p.path);
            }}
          >
            <X aria-hidden />
            {t("packs.forget")}
          </Button>
        </div>
      </li>
    );
  };

  return (
    <>
      <PageHeader title={t("packs.title")} description={t("packs.description")} />
      <div
        className={cn(
          "mb-6 flex flex-wrap items-center gap-3 rounded-lg border border-dashed p-4",
          dragging && "border-primary bg-primary/[0.06]",
        )}
      >
        <PackExportButton />
        <Button
          size="sm"
          variant="secondary"
          disabled={busy}
          onClick={() => {
            setHint(false);
            pick.mutate();
          }}
        >
          <Package aria-hidden />
          {t("pack.openButton")}
        </Button>
        <span className="text-sm text-muted-foreground">{t("packs.dropHint")}</span>
      </div>
      <div className="mb-3 space-y-2 empty:hidden">
        {working && <NoteBox level="info">{t("packs.working")}</NoteBox>}
        {hint && <NoteBox level="warning">{t("packs.onlyPacks")}</NoteBox>}
        {error && <NoteBox level="blocker">{errorText(error)}</NoteBox>}
      </div>
      <h2 className="mb-2 text-sm font-medium">{t("packs.mine")}</h2>
      {list.data && list.data.length > 0 ? (
        <>
          <ul className="space-y-2">{list.data.map(row)}</ul>
          <p className="mt-3 text-xs text-muted-foreground">{t("packs.forgetHint")}</p>
        </>
      ) : (
        !list.isPending && (
          <p className="text-sm text-muted-foreground" data-testid="packs-empty">
            {t("packs.empty")}
          </p>
        )
      )}
      {list.error && <p className="mt-2 text-sm text-destructive">{errorText(list.error)}</p>}
    </>
  );
}
