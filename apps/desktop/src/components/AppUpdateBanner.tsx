import { useMutation, useQuery } from "@tanstack/react-query";
import { Download } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";
import { useInstallSession } from "@/store/installSession";

/**
 * A newer GTAForge, looked up once at every start (docs/updater.md). Nothing
 * is shown offline, on an error, or during an analysis or install.
 */
export function AppUpdateBanner() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const [later, setLater] = useState(false);
  const working = useInstallSession((s) => s.analyzing || s.installing);
  const update = useQuery({
    queryKey: ["app-update"],
    queryFn: api.appUpdateCheck,
    retry: false,
    staleTime: Infinity,
  });
  const install = useMutation({ mutationFn: api.appUpdateInstall });
  const found = update.data;
  if (!found || later || working) return null;
  return (
    <div
      role="status"
      aria-label="app-update"
      className="flex items-center justify-between gap-3 border-b border-border/60 bg-raised/60 px-5 py-2 text-xs"
    >
      <p className="flex items-center gap-2">
        <Download className="size-3.5 shrink-0" aria-hidden />
        {install.isError
          ? errorText(install.error)
          : t(install.isPending ? "appUpdate.installing" : "appUpdate.found", {
              version: found.version,
            })}
      </p>
      <div className="flex gap-2">
        <Button
          size="sm"
          disabled={install.isPending}
          onClick={() => {
            install.mutate(found.version);
          }}
        >
          {t("appUpdate.install")}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={install.isPending}
          onClick={() => {
            setLater(true);
          }}
        >
          {t("appUpdate.later")}
        </Button>
      </div>
    </div>
  );
}
