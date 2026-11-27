import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Activity, Cpu, RotateCcw } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { engine, type ProgressEvent } from "@/lib/engine";
import { useErrorText } from "@/lib/useErrorText";

const PING_KEY = ["engine", "ping"] as const;

function Row({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-4 py-1.5 text-sm">
      <span className="text-muted-foreground">{label}</span>
      <span className="font-mono text-xs">{value}</span>
    </div>
  );
}

export function EngineStatusCard() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();

  const ping = useQuery({ queryKey: PING_KEY, queryFn: engine.ping, retry: false });

  const restart = useMutation({
    mutationFn: engine.restart,
    onSettled: () => qc.invalidateQueries({ queryKey: PING_KEY }),
  });

  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const selftest = useMutation({
    mutationFn: engine.selftest,
    onMutate: () => {
      setProgress(null);
    },
    onSettled: () => qc.invalidateQueries({ queryKey: PING_KEY }),
  });

  useEffect(() => {
    const unlisten = engine.onProgress((e) => {
      if (e.task === "selftest") setProgress(e);
    });
    return () => {
      void unlisten.then((f) => {
        f();
      });
    };
  }, []);

  const report = ping.data;
  const error = ping.error ?? restart.error ?? selftest.error;

  return (
    <Card>
      <CardHeader>
        <div className="flex items-center justify-between">
          <CardTitle className="flex items-center gap-2">
            <Cpu className="size-4 text-primary" aria-hidden />
            {t("engine.title")}
          </CardTitle>
          {ping.isPending ? (
            <Badge>{t("engine.notChecked")}</Badge>
          ) : report?.status.running ? (
            <Badge variant="success">{t("engine.running")}</Badge>
          ) : (
            <Badge variant="destructive">{t("engine.stopped")}</Badge>
          )}
        </div>
        {report && <CardDescription>{t("engine.pong")}</CardDescription>}
      </CardHeader>
      <CardContent>
        {report && (
          <div className="mb-4 divide-y divide-border/60">
            <Row label={t("engine.version")} value={report.engineVersion} />
            <Row
              label={t("engine.protocol")}
              value={
                report.protocolMatches ? (
                  `v${report.protocolVersion}`
                ) : (
                  <span className="text-destructive">
                    {t("engine.protocolMismatch", {
                      expected: report.expectedProtocolVersion,
                      actual: report.protocolVersion,
                    })}
                  </span>
                )
              }
            />
            <Row label={t("engine.latency")} value={`${report.latencyMs.toFixed(1)} ms`} />
            <Row label={t("engine.pid")} value={report.status.pid ?? "—"} />
            <Row label={t("engine.restarts")} value={report.status.restarts} />
          </div>
        )}

        {error && (
          <p role="alert" className="mb-4 text-sm text-destructive">
            {errorText(error)}
          </p>
        )}

        {(selftest.isPending || progress) && (
          <div className="mb-4">
            <div className="h-2 overflow-hidden rounded-full bg-muted">
              <div
                className="h-full bg-primary transition-[width]"
                style={{ width: `${Math.round((progress?.progress ?? 0) * 100)}%` }}
              />
            </div>
            <p className="mt-1 text-xs text-muted-foreground">
              {selftest.isSuccess
                ? t("engine.selftestDone", { steps: selftest.data })
                : (progress?.message ?? "…")}
            </p>
          </div>
        )}

        <div className="flex flex-wrap gap-2">
          <Button size="sm" onClick={() => void ping.refetch()} disabled={ping.isFetching}>
            <Activity aria-hidden />
            {t("engine.ping")}
          </Button>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              selftest.mutate();
            }}
            disabled={selftest.isPending}
          >
            {t("engine.selftest")}
          </Button>
          <Button
            size="sm"
            variant="outline"
            onClick={() => {
              restart.mutate();
            }}
            disabled={restart.isPending}
          >
            <RotateCcw aria-hidden />
            {t("engine.restart")}
          </Button>
        </div>
      </CardContent>
    </Card>
  );
}
