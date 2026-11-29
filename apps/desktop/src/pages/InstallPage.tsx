import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FileArchive, FolderOpen, UploadCloud } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { PageHeader } from "@/components/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  api,
  type BatchReport,
  type Claim,
  type Conflict,
  inTauri,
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
        {models.length > 0 && <span className="font-mono text-xs">{models.join(", ")}</span>}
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

function Report({ report }: { report: BatchReport }) {
  const { t } = useTranslation();
  return (
    <div className="space-y-4">
      {report.failures.map((f) => (
        <p key={f.path} role="alert" className="text-sm text-destructive">
          {f.path}: {f.message}
        </p>
      ))}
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
      {report.mods.map(({ analysis: a, readmes }) => (
        <Card key={a.modId} data-testid="mod-report">
          <CardHeader>
            <CardTitle>{a.modName}</CardTitle>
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
                <p className="text-warning">
                  {t("report.unclaimed", { count: a.unclaimed.length })}
                </p>
                <ul className="font-mono text-muted-foreground">
                  {a.unclaimed.map((u) => (
                    <li key={u}>{u}</li>
                  ))}
                </ul>
              </div>
            )}
            {readmes.map((r) => (
              <details key={r.rel} className="text-xs">
                <summary>{t("report.readme", { file: r.rel })}</summary>
                <pre className="mt-1 max-h-48 overflow-auto whitespace-pre-wrap rounded bg-muted p-2">
                  {r.text}
                </pre>
              </details>
            ))}
          </CardContent>
        </Card>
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

  const analyze = useMutation({
    mutationFn: (paths: string[]) => api.modsAnalyze(paths),
    onSuccess: (r) => {
      setDone(null);
      setReport(r);
    },
  });
  const install = useMutation({
    mutationFn: () => api.modsInstall(),
    onSuccess: (out) => {
      setDone(out);
      setReport(null);
      void qc.invalidateQueries({ queryKey: QK.installed });
    },
  });
  const pick = useMutation({
    mutationFn: (folder: boolean) => (folder ? api.modsPickFolder() : api.modsPickFiles()),
    onSuccess: (paths) => {
      if (paths.length > 0) analyze.mutate(paths);
    },
  });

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
        </div>
      </div>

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

      {report && (
        <div className="mt-4 space-y-4">
          <div className="flex items-center justify-between">
            <p className="text-sm">{t("install.summary", { count: report.installable })}</p>
            <div className="flex gap-2">
              <Button
                variant="ghost"
                onClick={() => {
                  setReport(null);
                }}
                disabled={busy}
              >
                {t("common.cancel")}
              </Button>
              <Button
                onClick={() => {
                  install.mutate();
                }}
                disabled={busy || report.installable === 0}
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
