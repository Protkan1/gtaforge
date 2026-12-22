import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Link, useSearchParams } from "react-router";
import { BackupLocationCard } from "@/components/BackupLocationCard";
import { ChecksPanel } from "@/components/ChecksPanel";
import { DependenciesPanel } from "@/components/DependenciesPanel";
import { DiskUsagePanel } from "@/components/DiskUsagePanel";
import { GameCard } from "@/components/GameCard";
import { LaunchCheckCard } from "@/components/LaunchCheckCard";
import { PageHeader } from "@/components/PageHeader";
import { SupportReportButton } from "@/components/SupportReportButton";
import { SystemStatusCard } from "@/components/SystemStatusCard";
import { Button } from "@/components/ui/button";
import { api, QK } from "@/lib/api";
import { cn } from "@/lib/utils";

type Tab = "checks" | "deps" | "disk";

export function DoctorPage() {
  const { t } = useTranslation();
  const [params, setParams] = useSearchParams();
  const raw = params.get("tab");
  const tab: Tab = raw === "deps" || raw === "disk" ? raw : "checks";
  const setTab = (next: Tab) => {
    setParams(next === "checks" ? {} : { tab: next });
  };

  const qc = useQueryClient();
  const firstRun = useQuery({ queryKey: QK.firstRun, queryFn: api.firstRunCheck, retry: false });
  const dismiss = useMutation({
    mutationFn: api.dismissDepsPrompt,
    onSuccess: () => qc.invalidateQueries({ queryKey: QK.firstRun }),
  });

  return (
    <>
      <PageHeader title={t("doctor.title")} description={t("doctor.description")}>
        <div className="flex flex-wrap items-center justify-end gap-2">
          <SupportReportButton />
          <Button asChild size="sm" variant="secondary">
            <Link to="/setup">{t("setup.reopen")}</Link>
          </Button>
        </div>
      </PageHeader>

      <div role="tablist" aria-label={t("doctor.title")} className="mb-4 flex gap-1 border-b">
        {(["checks", "deps", "disk"] as const).map((id) => (
          <button
            key={id}
            role="tab"
            aria-selected={tab === id}
            onClick={() => {
              setTab(id);
            }}
            className={cn(
              "-mb-px border-b-2 px-4 py-2 text-sm transition-colors",
              tab === id
                ? "border-primary font-medium text-foreground"
                : "border-transparent text-muted-foreground hover:text-foreground",
            )}
          >
            {t(`doctor.tabs.${id}`)}
          </button>
        ))}
      </div>

      {tab === "deps" && firstRun.data?.showDependencies && (
        <div className="mb-4 flex items-center justify-between gap-3 rounded-md border border-warning/40 bg-warning/10 px-4 py-2 text-sm text-warning">
          <span>{t("deps.firstRun")}</span>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              dismiss.mutate();
            }}
          >
            {t("deps.dismiss")}
          </Button>
        </div>
      )}

      {tab === "checks" ? (
        <div className="grid gap-4 xl:grid-cols-2">
          <div className="space-y-4">
            <GameCard />
            <LaunchCheckCard />
            <SystemStatusCard />
            <BackupLocationCard />
            <BackupLocationCard which="store" />
          </div>
          <ChecksPanel
            onOpenDependencies={() => {
              setTab("deps");
            }}
          />
        </div>
      ) : tab === "deps" ? (
        <DependenciesPanel />
      ) : (
        <DiskUsagePanel />
      )}
    </>
  );
}
