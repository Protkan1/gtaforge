import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { ChecksPanel } from "@/components/ChecksPanel";
import { DependenciesPanel } from "@/components/DependenciesPanel";
import { DroppedDeps } from "@/components/DroppedDeps";
import { GameCard } from "@/components/GameCard";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/ui/button";
import { NoteBox } from "@/components/ui/note";
import { api, QK } from "@/lib/api";
import { depsToInstall } from "@/lib/droppedDeps";
import { useErrorText } from "@/lib/useErrorText";
import { useFileDrop } from "@/lib/useFileDrop";
import { cn } from "@/lib/utils";
import { useInstallSession } from "@/store/installSession";

const STEPS = ["game", "checks", "deps", "done"] as const;
type Step = (typeof STEPS)[number];

/** Release blocker 40: the first run, step by step: the game, the Doctor's
 * checks, then each missing required dependency with why and how. The parts
 * are the ones the Doctor and Install pages use. */
export function SetupPage() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const [step, setStep] = useState<Step>("game");
  // Dependencies the user wants to do later.
  const [later, setLater] = useState<string[]>([]);
  const info = useQuery({ queryKey: QK.systemInfo, queryFn: api.systemInfo, retry: false });
  const hasGame = !!info.data?.game;
  const deps = useQuery({
    queryKey: QK.deps,
    queryFn: api.depsStatus,
    retry: false,
    enabled: hasGame,
  });
  const required = (deps.data ?? []).filter((d) => d.requirement === "required");
  const missing = required.filter((d) => d.state === "missing" || d.state === "incompatible");
  const current = missing.find((d) => !later.includes(d.id));

  const { report, depPicks, analyzing, installing, put } = useInstallSession();
  const refresh = () => {
    for (const key of [QK.deps, QK.doctor, QK.firstRun])
      void qc.invalidateQueries({ queryKey: key });
  };
  const drop = useMutation({
    mutationFn: (paths: string[]) => api.modsAnalyze(paths),
    onMutate: () => {
      useInstallSession.setState({ report: null, done: null, items: [], depPicks: {} });
    },
    onSuccess: (r) => {
      put("report", r);
      // Mods belong on the Install page, with everything dropped so far.
      if (r.mods.length > 0) void navigate("/");
    },
  });
  const install = useMutation({
    mutationFn: async () => {
      await api.depsInstallDropped(depsToInstall(report, depPicks));
      put("report", await api.modsCurrent());
    },
    onSettled: refresh,
  });
  const finish = useMutation({
    mutationFn: () => api.dismissDepsPrompt(),
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: QK.firstRun });
      void navigate("/");
    },
  });
  const busy = drop.isPending || install.isPending || analyzing || installing;
  const { dragging } = useFileDrop(
    (paths) => {
      drop.mutate(paths);
    },
    busy || step !== "deps",
  );
  const found = step === "deps" && report && report.mods.length === 0 ? report : null;
  const hasFound = found !== null && ((found.deps ?? []).length > 0 || !!found.bareGameconfig);
  const error = drop.error ?? install.error ?? (step === "deps" ? deps.error : null);
  const index = STEPS.indexOf(step);
  const go = (by: number) => {
    setStep(STEPS[index + by] ?? step);
  };

  return (
    <>
      <PageHeader title={t("setup.title")} description={t("setup.description")}>
        <Button
          size="sm"
          variant="ghost"
          disabled={finish.isPending}
          onClick={() => {
            finish.mutate();
          }}
        >
          {t("setup.skip")}
        </Button>
      </PageHeader>
      <ol className="mb-6 flex flex-wrap gap-4 text-sm" aria-label={t("setup.title")}>
        {STEPS.map((s, i) => (
          <li
            key={s}
            aria-current={s === step ? "step" : undefined}
            className={cn(s === step ? "font-medium text-primary" : "text-muted-foreground")}
          >
            {i + 1}. {t(`setup.step.${s}`)}
          </li>
        ))}
      </ol>
      <section className="max-w-3xl space-y-4" data-testid={`setup-${step}`}>
        <p className="text-sm">{t(`setup.text.${step}`)}</p>
        {step === "game" && <GameCard />}
        {step === "checks" && (
          <ChecksPanel
            onOpenDependencies={() => {
              setStep("deps");
            }}
          />
        )}
        {step === "deps" && (
          <>
            {current ? (
              <>
                <h2 className="text-sm font-medium" data-testid="setup-progress">
                  {t("setup.progress", {
                    done: required.length - missing.length,
                    total: required.length,
                  })}
                </h2>
                <DependenciesPanel key={current.id} only={current.id} />
                <div
                  className={cn(
                    "rounded-lg border border-dashed p-4 text-sm",
                    dragging && "border-primary bg-primary/[0.06]",
                  )}
                  data-testid="setup-how"
                >
                  <p className="font-medium">{t("setup.howTitle")}</p>
                  <p className="text-muted-foreground">{t(`setup.how.${current.id}`)}</p>
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy}
                  onClick={() => {
                    setLater((l) => [...l, current.id]);
                  }}
                >
                  {t("setup.later")}
                </Button>
              </>
            ) : (
              deps.data && (
                <NoteBox level={missing.length > 0 ? "warning" : "info"}>
                  {missing.length > 0
                    ? t("setup.left", { names: missing.map((d) => d.name).join(", ") })
                    : t("setup.complete")}
                </NoteBox>
              )
            )}
            {drop.isPending && <p className="text-sm">{t("install.working")}</p>}
            {found && hasFound && (
              <div data-testid="setup-dropped">
                <DroppedDeps
                  report={found}
                  picks={depPicks}
                  busy={busy}
                  onPick={(id, pick) => {
                    put("depPicks", (p) => ({ ...p, [id]: pick }));
                  }}
                />
                {depsToInstall(found, depPicks).length > 0 && (
                  <Button
                    disabled={busy}
                    onClick={() => {
                      install.mutate();
                    }}
                  >
                    {install.isPending ? t("common.working") : t("setup.install")}
                  </Button>
                )}
              </div>
            )}
            {found && !hasFound && <NoteBox level="warning">{t("setup.unknownFile")}</NoteBox>}
          </>
        )}
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {errorText(error)}
          </p>
        )}
        <div className="flex gap-2">
          {index > 0 && (
            <Button
              variant="secondary"
              disabled={busy}
              onClick={() => {
                go(-1);
              }}
            >
              {t("setup.back")}
            </Button>
          )}
          {step === "done" ? (
            <Button
              disabled={finish.isPending}
              onClick={() => {
                finish.mutate();
              }}
            >
              {t("setup.finish")}
            </Button>
          ) : (
            <Button
              disabled={busy || !hasGame}
              onClick={() => {
                go(1);
              }}
            >
              {t("setup.next")}
            </Button>
          )}
        </div>
      </section>
    </>
  );
}
