import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { api, QK } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";
import { useInstallSession } from "@/store/installSession";

const ID = "gameconfig-lml";

/** Downloads the pinned gameconfig and installs it, on one click; when that
 * fails, the way by hand (official page, drop the zip). */
export function GameconfigDownload({ busy }: { busy: boolean }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const install = useMutation({
    mutationFn: async () => {
      await api.depsDownload(ID);
      await api.depsConfirmInstall(ID);
      // The open report was made without it.
      const report = await api.modsCurrent();
      useInstallSession.setState((s) => ({
        report: report ?? (s.report && { ...s.report, bareGameconfig: false }),
      }));
    },
    onSettled: () => {
      for (const key of [QK.deps, QK.doctor, QK.firstRun])
        void qc.invalidateQueries({ queryKey: key });
    },
  });
  return (
    <div className="mt-2 space-y-2" data-testid="gameconfig-download">
      <Button
        size="sm"
        disabled={busy || install.isPending}
        onClick={() => {
          install.mutate();
        }}
      >
        {t(install.isPending ? "deps.gameconfig.working" : "deps.gameconfig.install")}
      </Button>
      {install.error && (
        <div className="space-y-2 text-xs">
          <p role="alert" className="text-destructive">
            {errorText(install.error)}
          </p>
          <p>{t("deps.gameconfig.fallback")}</p>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              void api.depsOpenPage(ID).catch(() => undefined);
            }}
          >
            {t("deps.actions.openPage")}
          </Button>
        </div>
      )}
    </div>
  );
}
