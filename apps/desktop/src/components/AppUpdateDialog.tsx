import { useIsMutating, useMutation, useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLocation } from "react-router";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { api, QK } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";
import { useLaunchCheck } from "@/lib/useLaunchCheck";
import { useAppUpdate } from "@/store/appUpdate";
import { useInstallSession } from "@/store/installSession";

/** Any window, panel or menu that is open now. */
const OPEN = '[role="dialog"], [role="alertdialog"], [role="menu"]';

/** True while the user or GTAForge is in the middle of something. */
function useOccupied(): boolean {
  const { pathname } = useLocation();
  const mods = useInstallSession((s) => s.analyzing || s.installing || s.report !== null);
  const firstRun = useQuery({ queryKey: QK.firstRun, queryFn: api.firstRunCheck, retry: false });
  const launch = useLaunchCheck().data;
  const helper = !!launch && (launch.off.length > 0 || launch.waiting);
  // Every change the app makes (remove, disable, move a folder…).
  const changing = useIsMutating() > 0;
  return mods || changing || helper || firstRun.isPending || pathname === "/setup";
}

/**
 * The window of a downloaded update. It comes up once per start, when
 * nothing else is going on, and installs only on the user's word.
 */
export function AppUpdateDialog() {
  const { t, i18n } = useTranslation();
  const errorText = useErrorText();
  const { phase, update, later, setLater, start } = useAppUpdate();
  const occupied = useOccupied();
  const [open, setOpen] = useState(false);
  const install = useMutation({ mutationFn: api.appUpdateInstall });

  useEffect(() => {
    void start();
  }, [start]);

  const wanted = phase === "ready" && !later;
  useEffect(() => {
    if (!wanted || open || occupied) return;
    const look = () => {
      if (!document.querySelector(OPEN)) setOpen(true);
    };
    const id = setInterval(look, 500);
    return () => {
      clearInterval(id);
    };
  }, [wanted, open, occupied]);

  if (!update) return null;
  const news = update.news[i18n.language === "en" ? "en" : "tr"];
  const close = () => {
    if (install.isPending) return;
    install.reset();
    setOpen(false);
    setLater(true);
  };
  return (
    <Dialog
      open={wanted && open}
      title={t("appUpdate.title", { version: update.version })}
      onClose={close}
      footer={
        <>
          <Button variant="ghost" disabled={install.isPending} onClick={close}>
            {t("appUpdate.later")}
          </Button>
          <Button
            disabled={install.isPending}
            onClick={() => {
              install.mutate(update.version);
            }}
          >
            {t(install.isPending ? "appUpdate.installing" : "appUpdate.install")}
          </Button>
        </>
      }
    >
      <div className="space-y-3">
        {news.length > 0 && (
          <>
            <p className="font-medium">{t("appUpdate.news")}</p>
            <ul className="list-disc space-y-1 pl-5">
              {news.map((line) => (
                <li key={line}>{line}</li>
              ))}
            </ul>
          </>
        )}
        <p className="text-muted-foreground">{t("appUpdate.hint")}</p>
        {install.isError && (
          <p role="alert" className="text-destructive">
            {errorText(install.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
