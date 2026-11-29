import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FileArchive, FolderOpen, UploadCloud, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { EditableThumb } from "@/components/EditableThumb";
import { PageHeader } from "@/components/PageHeader";
import { Plate } from "@/components/Plate";
import { Badge, type BadgeProps } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  api,
  type BatchReport,
  type Claim,
  type Conflict,
  inTauri,
  type ItemProgress,
  type ModReport,
  type ModsInstallOutcome,
  type Note,
  QK,
} from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

const CONFIDENT = 70;

/** Translates a report note; unknown codes fall back to the raw code. */
function useNote() {
  const { t, i18n } = useTranslation();
  return (kind: string, n: Note) => {
    const key = `report.${kind}.${n.code}`;
    const args = Object.fromEntries(n.args.map((a, i) => [`a${String(i)}`, a]));
    return i18n.exists(key) ? t(key, args) : `${n.code} ${n.args.join(" · ")}`;
  };
}

function ClaimView({ claim }: { claim: Claim }) {
  const { t } = useTranslation();
  const note = useNote();
  const models = claim.detail.type === "vehicle" ? claim.detail.models.map((m) => m.modelName) : [];
  const large = claim.detail.type === "vehicle" && claim.detail.largeResources.length > 0;
  return (
    <div className="space-y-1.5 rounded-md border border-border/60 p-3" data-testid="claim">
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-medium">{claim.title}</span>
        <Badge variant={claim.score >= CONFIDENT ? "success" : "warning"}>
          {t("report.score", { score: claim.score })}
        </Badge>
        {models.map((m) => (
          <Plate key={m} name={m} size="sm" />
        ))}
      </div>
      {claim.blocker && (
        <p className="text-xs text-destructive">{note("blocker", claim.blocker)}</p>
      )}
      {claim.question && (
        <p className="text-xs text-warning">{t("report.question.choose_variant")}</p>
      )}
      {large && <p className="text-xs text-muted-foreground">{t("report.largeNote")}</p>}
      <ul className="space-y-0.5 text-xs text-muted-foreground">
        {claim.evidence.map((n, i) => (
          <li key={`e${String(i)}`}>✓ {note("evidence", n)}</li>
        ))}
        {claim.infos.map((n, i) => (
          <li key={`i${String(i)}`}>{note("info", n)}</li>
        ))}
        {claim.warnings.map((n, i) => (
          <li key={`w${String(i)}`} className="text-warning">
            ⚠ {note("warning", n)}
          </li>
        ))}
      </ul>
      {claim.ignored.length > 0 && (
        <details className="text-xs text-muted-foreground">
          <summary>{t("report.ignoredSummary", { count: claim.ignored.length })}</summary>
          <ul className="mt-1 max-h-40 overflow-auto font-mono">
            {claim.ignored.map((i) => (
              <li key={i.rel}>
                {i.rel} — {note("ignored", i.reason)}
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}

function ConflictView({ c }: { c: Conflict }) {
  const { t } = useTranslation();
  const first = c.suggestions[0];
  const fix =
    first === undefined
      ? ""
      : first.type === "rename"
        ? t("report.fix.rename", { from: first.from, to: first.to })
        : first.type === "reassignId"
          ? t("report.fix.reassignId", { from: first.from, to: first.to })
          : t("report.fix.skip");
  return (
    <li className="text-xs" data-testid="conflict">
      <span className="text-warning">
        {t(`report.conflict.${c.kind}`, { value: c.value })}
        {c.vanilla && ` ${t("report.conflict.vanilla")}`}
        {c.installed.length > 0 &&
          ` ${t("report.conflict.installed", { mods: c.installed.join(", ") })}`}
      </span>
      {fix && <span className="text-muted-foreground"> → {fix}</span>}
    </li>
  );
}

function ModCard({ mod }: { mod: ModReport }) {
  const { t } = useTranslation();
  const a = mod.analysis;
  const firstModel = a.claims.flatMap((c) =>
    c.detail.type === "vehicle" ? c.detail.models : [],
  )[0];
  return (
    <Card data-testid="mod-report">
      <CardHeader className="flex flex-row items-start gap-4">
        <EditableThumb
          modId={a.modId}
          src={mod.thumbnail}
          kind={a.claims.some((c) => c.detail.type === "vehicle") ? "vehicle" : "other"}
          model={firstModel?.modelName}
          vehicleClass={firstModel?.vehicleClass}
          title={mod.displayName ?? mod.cleanName}
          className="w-40 shrink-0"
        />
        <div className="min-w-0 space-y-1">
          <CardTitle>{mod.displayName ?? mod.cleanName}</CardTitle>
          {mod.displayName && <p className="text-xs text-muted-foreground">{mod.cleanName}</p>}
          <p className="truncate font-mono text-[10px] text-muted-foreground">{a.modName}</p>
        </div>
      </CardHeader>
      <CardContent className="space-y-3">
        {a.claims.length === 0 && (
          <p className="text-sm text-warning">{t("report.nothingRecognised")}</p>
        )}
        {a.claims.map((c, i) => (
          <ClaimView key={`${c.title}-${String(i)}`} claim={c} />
        ))}
        {a.unclaimed.length > 0 && (
          <div className="text-xs">
            <p className="text-warning">{t("report.unclaimed", { count: a.unclaimed.length })}</p>
            <ul className="font-mono text-muted-foreground">
              {a.unclaimed.map((u) => (
                <li key={u}>{u}</li>
              ))}
            </ul>
          </div>
        )}
        {mod.readmes.map((r) => (
          <details key={r.rel} className="text-xs">
            <summary>{t("report.readme", { file: r.rel })}</summary>
            <pre className="mt-1 max-h-48 overflow-auto rounded bg-muted p-2 whitespace-pre-wrap">
              {r.text}
            </pre>
          </details>
        ))}
      </CardContent>
    </Card>
  );
}

const STAGE_VARIANT: Record<ItemProgress["stage"], NonNullable<BadgeProps["variant"]>> = {
  queued: "outline",
  unpacking: "warning",
  analysing: "warning",
  done: "success",
  failed: "destructive",
  cancelled: "outline",
};

/** One row per dropped item, live while the analysis runs. */
function ProgressList({ items }: { items: ItemProgress[] }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  return (
    <ul className="space-y-1" data-testid="progress">
      {items.map((it) => (
        <li
          key={it.index}
          className="flex flex-wrap items-center gap-2 text-sm"
          data-stage={it.stage}
        >
          <Badge variant={STAGE_VARIANT[it.stage]}>{t(`install.stage.${it.stage}`)}</Badge>
          <span className="font-mono text-xs">{it.name}</span>
          {it.stage === "failed" && (
            <span className="text-xs text-destructive">
              {errorText({ code: it.code ?? "E_INSTALL", message: it.message ?? "" })}
            </span>
          )}
        </li>
      ))}
    </ul>
  );
}

function Report({ report }: { report: BatchReport }) {
  const { t } = useTranslation();
  return (
    <div className="space-y-4">
      {report.conflicts.length > 0 && (
        <Card>
          <CardHeader>
            <CardTitle>{t("report.conflicts")}</CardTitle>
            <CardDescription>{t("report.conflictsHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            <ul className="space-y-1">
              {report.conflicts.map((c) => (
                <ConflictView key={`${c.kind}:${c.value}`} c={c} />
              ))}
            </ul>
          </CardContent>
        </Card>
      )}
      {report.mods.map((m) => (
        <ModCard key={m.analysis.modId} mod={m} />
      ))}
    </div>
  );
}

export function InstallPage() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const [report, setReport] = useState<BatchReport | null>(null);
  const [done, setDone] = useState<ModsInstallOutcome | null>(null);
  const [dragging, setDragging] = useState(false);
  const [items, setItems] = useState<ItemProgress[]>([]);

  // Live progress of the running analysis.
  useEffect(() => {
    const un = api.onModsProgress((p) => {
      setItems((prev) => {
        const next = prev.filter((x) => x.index !== p.index);
        next.push(p);
        return next.sort((a, b) => a.index - b.index);
      });
    });
    return () => {
      void un.then((f) => {
        f();
      });
    };
  }, []);

  const analyze = useMutation({
    mutationFn: (paths: string[]) => api.modsAnalyze(paths),
    onMutate: () => {
      setDone(null);
      setReport(null);
      setItems([]);
    },
    onSuccess: (r) => {
      setReport(r);
    },
  });
  const install = useMutation({
    mutationFn: () => api.modsInstall(),
    onSuccess: (out) => {
      setDone(out);
      setReport(null);
      setItems([]);
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const pick = useMutation({
    mutationFn: (folder: boolean) => (folder ? api.modsPickFolder() : api.modsPickFiles()),
    onSuccess: (paths) => {
      if (paths.length > 0) analyze.mutate(paths);
    },
  });
  const cancel = useMutation({ mutationFn: () => api.modsCancel() });

  // Files dropped on the window (Tauri gives real paths).
  useEffect(() => {
    if (!inTauri()) return;
    let un: (() => void) | undefined;
    void import("@tauri-apps/api/webview").then(({ getCurrentWebview }) =>
      getCurrentWebview()
        .onDragDropEvent((ev) => {
          if (ev.payload.type === "over" || ev.payload.type === "enter") setDragging(true);
          else if (ev.payload.type === "leave") setDragging(false);
          else {
            setDragging(false);
            if (ev.payload.paths.length > 0) analyze.mutate(ev.payload.paths);
          }
        })
        .then((f) => {
          un = f;
        }),
    );
    return () => un?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- subscribe once
  }, []);

  const busy = analyze.isPending || install.isPending || pick.isPending;
  const error = analyze.error ?? install.error ?? pick.error;
  // Finished items are shown at once, before the whole batch is done.
  const early: ModReport[] = report
    ? []
    : items.flatMap((it) => (it.stage === "done" && it.report ? [it.report] : []));

  return (
    <>
      <PageHeader title={t("install.title")} description={t("install.description")} />
      <div
        data-testid="dropzone"
        className={`flex h-40 flex-col items-center justify-center gap-3 rounded-lg border-2 border-dashed text-muted-foreground ${dragging ? "border-primary" : "border-border"}`}
      >
        <UploadCloud className="size-8" aria-hidden />
        <p className="text-sm">{busy ? t("install.working") : t("install.dropzone")}</p>
        <div className="flex gap-2">
          <Button
            size="sm"
            variant="secondary"
            disabled={busy}
            onClick={() => {
              pick.mutate(false);
            }}
          >
            <FileArchive aria-hidden />
            {t("install.pickFiles")}
          </Button>
          <Button
            size="sm"
            variant="secondary"
            disabled={busy}
            onClick={() => {
              pick.mutate(true);
            }}
          >
            <FolderOpen aria-hidden />
            {t("install.pickFolder")}
          </Button>
          {analyze.isPending && (
            <Button
              size="sm"
              variant="ghost"
              disabled={cancel.isPending}
              onClick={() => {
                cancel.mutate();
              }}
            >
              <X aria-hidden />
              {t("install.cancel")}
            </Button>
          )}
        </div>
      </div>

      {items.length > 0 && (
        <div className="mt-4">
          <ProgressList items={items} />
        </div>
      )}

      {error && (
        <p role="alert" className="mt-3 text-sm text-destructive">
          {errorText(error)}
        </p>
      )}

      {done && (
        <Card className="mt-4" data-testid="install-done">
          <CardContent className="space-y-1 pt-6 text-sm">
            <p className="text-success">
              {t("install.done", { packs: done.packs.join(", ") || "—" })}
            </p>
            {done.skipped.map((s) => (
              <p key={s} className="text-xs text-warning">
                {t("install.skippedPart", { part: s })}
              </p>
            ))}
            <p className="text-xs text-muted-foreground">{t("install.testHint")}</p>
            <Link className="text-xs underline" to="/installed">
              {t("install.toInstalled")}
            </Link>
          </CardContent>
        </Card>
      )}

      {early.length > 0 && (
        <div className="mt-4 space-y-4">
          {early.map((m) => (
            <ModCard key={m.analysis.modId} mod={m} />
          ))}
        </div>
      )}

      {report && (
        <div className="mt-4 space-y-4">
          <div className="flex items-center justify-between">
            <p className="text-sm">{t("install.summary", { count: report.installable })}</p>
            <div className="flex gap-2">
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => {
                  setReport(null);
                  setItems([]);
                }}
              >
                {t("common.cancel")}
              </Button>
              <Button
                disabled={busy || report.installable === 0}
                onClick={() => {
                  install.mutate();
                }}
              >
                {install.isPending ? t("common.working") : t("install.confirm")}
              </Button>
            </div>
          </div>
          <Report report={report} />
        </div>
      )}
    </>
  );
}
