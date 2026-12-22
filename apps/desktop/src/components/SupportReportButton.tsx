import { useMutation } from "@tanstack/react-query";
import { Copy } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { api, type SupportReport } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

/** Copies the report and shows exactly what was copied. Nothing is sent. */
export function SupportReportButton() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const [copied, setCopied] = useState(false);

  const textOf = (r: SupportReport): string => {
    const mods = (on: boolean) => r.mods.filter((m) => m.enabled === on).map((m) => `- ${m.name}`);
    const [on, off] = [mods(true), mods(false)];
    return [
      `GTAForge ${r.appVersion}`,
      `${t("doctor.report.build")}: ${r.build === null ? "?" : String(r.build)}${r.exeVersion ? ` (${r.exeVersion})` : ""}`,
      `${t("doctor.report.store")}: ${r.store ? t(`doctor.game.sources.${r.store}`) : t("doctor.report.unknown")}`,
      `${t("doctor.report.disk")}: ${t(`doctor.report.place.${r.disk}`)}`,
      "",
      `${t("doctor.report.deps")}:`,
      ...r.deps.map(
        (d) => `- ${d.name}: ${t(`deps.state.${d.state}`)}${d.version ? ` (${d.version})` : ""}`,
      ),
      "",
      `${t("doctor.report.mods", { count: on.length })}:`,
      ...(on.length > 0 ? on : ["-"]),
      ...(off.length > 0
        ? ["", `${t("doctor.report.modsOff", { count: off.length })}:`, ...off]
        : []),
    ].join("\n");
  };
  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  };
  const report = useMutation({
    mutationFn: async () => {
      const text = textOf(await api.supportReport());
      await copy(text);
      return text;
    },
  });
  return (
    <>
      <Button
        size="sm"
        variant="secondary"
        disabled={report.isPending}
        onClick={() => {
          report.mutate();
        }}
      >
        <Copy aria-hidden />
        {report.isPending ? t("common.working") : t("doctor.report.button")}
      </Button>
      {report.error && (
        <p role="alert" className="text-xs text-destructive">
          {errorText(report.error)}
        </p>
      )}
      <Dialog
        open={report.data !== undefined}
        title={t("doctor.report.title")}
        onClose={() => {
          report.reset();
        }}
        footer={
          <>
            <Button
              variant="ghost"
              onClick={() => {
                if (report.data) void copy(report.data);
              }}
            >
              {t("doctor.report.copyAgain")}
            </Button>
            <Button
              onClick={() => {
                report.reset();
              }}
            >
              {t("doctor.report.close")}
            </Button>
          </>
        }
      >
        <p className="text-sm" role="status">
          {t(copied ? "doctor.report.copied" : "doctor.report.notCopied")}
        </p>
        <pre
          data-testid="support-report"
          className="mt-3 max-h-80 overflow-auto rounded border p-3 text-xs whitespace-pre-wrap select-text"
        >
          {report.data}
        </pre>
      </Dialog>
    </>
  );
}
