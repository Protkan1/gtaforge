import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FileArchive } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { AnalysisStrip } from "@/components/AnalysisStrip";
import { Dropzone } from "@/components/Dropzone";
import { EditableThumb } from "@/components/EditableThumb";
import { PageHeader } from "@/components/PageHeader";
import { Plate } from "@/components/Plate";
import { Badge } from "@/components/ui/badge";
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

/** An archive that could not be analysed keeps its own red-edged row. */
function FailedRow({ item }: { item: ItemProgress }) {
  const errorText = useErrorText();
  return (
    <div
      className="flex items-center gap-4 rounded-md border-l-2 border-destructive bg-card px-4 py-3"
      data-testid="failed-archive"
    >
      <FileArchive className="size-5 shrink-0 text-destructive" aria-hidden />
      <div className="min-w-0">
        <p className="truncate font-medium">{item.name}</p>
        <p className="text-sm text-destructive">
          {errorText({ code: item.code ?? "E_INSTALL", message: item.message ?? "" })}
        </p>
      </div>
    </div>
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
  const [drops, setDrops] = useState(0);
  const [runs, setRuns] = useState(0);
  const startedAt = useRef(0);
  const [elapsed, setElapsed] = useState<number | null>(null);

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
      setElapsed(null);
      setRuns((n) => n + 1);
      startedAt.current = Date.now();
    },
    onSuccess: (r) => {
      setReport(r);
    },
    onSettled: () => {
      setElapsed(Date.now() - startedAt.current);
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

  const failedItems = items.filter((it) => it.stage === "failed");
  const busy = analyze.isPending || install.isPending || pick.isPending;
  const busyRef = useRef(busy);
  const analyzeRef = useRef(analyze.mutate);
  useEffect(() => {
    busyRef.current = busy;
    analyzeRef.current = analyze.mutate;
  });

  // Files dropped on the window (Tauri gives real paths).
  useEffect(() => {
    if (!inTauri()) return;
    // The listener is registered asynchronously: if the page is gone (or
    // React re-runs the effect) before it is ready, remove it at once, or
    // every drop would start one analysis per leaked listener.
    let un: (() => void) | undefined;
    let gone = false;
    void import("@tauri-apps/api/webview").then(({ getCurrentWebview }) =>
      getCurrentWebview()
        .onDragDropEvent((ev) => {
          if (ev.payload.type === "over" || ev.payload.type === "enter") setDragging(true);
          else if (ev.payload.type === "leave") setDragging(false);
          else {
            setDragging(false);
            if (ev.payload.paths.length > 0 && !busyRef.current) {
              setDrops((n) => n + 1);
              analyzeRef.current(ev.payload.paths);
            }
          }
        })
        .then((f) => {
          if (gone) f();
          else un = f;
        }),
    );
    return () => {
      gone = true;
      un?.();
    };
  }, []);

  // A second analysis request while one runs is refused by the backend and
  // is not an error for the user.
  const analyzeError =
    (analyze.error as { code?: string } | null)?.code === "E_ANALYSIS_BUSY" ? null : analyze.error;
  const error = analyzeError ?? install.error ?? pick.error;
  // Finished items are shown at once, before the whole batch is done.
  const early: ModReport[] = report
    ? []
    : items.flatMap((it) => (it.stage === "done" && it.report ? [it.report] : []));

  return (
    <>
      <PageHeader title={t("install.title")} description={t("install.description")} />
      <Dropzone
        dragging={dragging}
        busy={busy}
        drops={drops}
        onPickFiles={() => {
          pick.mutate(false);
        }}
        onPickFolder={() => {
          pick.mutate(true);
        }}
      />

      {items.length > 0 && (
        <AnalysisStrip
          key={runs}
          items={items}
          running={analyze.isPending}
          elapsedMs={elapsed}
          cancelling={cancel.isPending}
          onCancel={() => {
            cancel.mutate();
          }}
        />
      )}

      {failedItems.length > 0 && (
        <div className="mt-4 space-y-2">
          {failedItems.map((it) => (
            <FailedRow key={it.index} item={it} />
          ))}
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
