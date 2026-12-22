import { Loader2 } from "lucide-react";
import { MotionConfig } from "motion/react";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { NavLink, Outlet, useLocation } from "react-router";
import { cn } from "@/lib/utils";
import { AppUpdateDialog } from "./AppUpdateDialog";
import { LaunchCheckBanner } from "@/components/LaunchCheckBanner";
import { BuildChangeBanner } from "./BuildChangeBanner";
import { FirstRunRedirect } from "./FirstRunRedirect";
import { NAV_ITEMS } from "./nav";
import { listenSession, useInstallSession } from "@/store/installSession";
import { useAppUpdate } from "@/store/appUpdate";
import { useSettings } from "@/store/settings";
import { SafetyBanner } from "./SafetyBanner";
import { ReShadeAutoFix } from "./ReShadeAutoFix";
import { Toaster } from "./Toaster";

/** A running analysis or install, seen from every other page. */
function BackgroundWork() {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const analyzing = useInstallSession((s) => s.analyzing);
  const installing = useInstallSession((s) => s.installing);
  const items = useInstallSession((s) => s.items);
  if ((!analyzing && !installing) || pathname === "/") return null;
  const finished = items.filter((i) => i.stage === "done" || i.stage === "failed").length;
  return (
    <NavLink
      to="/"
      data-testid="background-work"
      className="mx-2 mt-3 flex items-center gap-2 rounded-md bg-raised/60 px-3 py-2 text-xs text-muted-foreground hover:text-foreground"
    >
      <Loader2 className="size-3.5 animate-spin" aria-hidden />
      {installing
        ? t("install.backgroundInstall")
        : t("install.backgroundAnalysis", { done: finished, total: items.length })}
    </NavLink>
  );
}

/** The mark that stays after "Sonra", or while an update waits. */
function UpdateMark() {
  const { t } = useTranslation();
  const waits = useAppUpdate((s) => s.phase === "ready" || s.phase === "found");
  if (!waits) return null;
  return (
    <span
      role="img"
      aria-label={t("appUpdate.mark")}
      title={t("appUpdate.mark")}
      className="ml-auto size-2 rounded-full bg-primary"
    />
  );
}

export function Layout() {
  const { t } = useTranslation();
  const reduce = useSettings((s) => s.reduceMotion);
  // Progress events are heard on every page (the store keeps them).
  useEffect(() => listenSession(), []);
  return (
    <MotionConfig reducedMotion={reduce ? "always" : "user"}>
      <div className="flex h-full">
        <aside className="flex w-56 shrink-0 flex-col bg-card/50">
          <div className="px-5 py-5">
            <div className="font-display text-xl">
              <span className="text-primary">GTA</span>Forge
            </div>
            <div className="text-xs text-muted-foreground">{t("app.tagline")}</div>
          </div>
          <nav className="flex flex-col gap-0.5 px-2">
            {NAV_ITEMS.map(({ to, key, icon: Icon }) => (
              <NavLink
                key={to}
                to={to}
                end={to === "/"}
                className={({ isActive }) =>
                  cn(
                    "relative flex items-center gap-3 rounded-md px-3 py-2 text-sm transition-colors outline-none focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-ring",
                    isActive
                      ? "bg-raised/70 text-foreground before:absolute before:inset-y-2 before:left-0 before:w-0.5 before:rounded-full before:bg-primary"
                      : "text-muted-foreground hover:bg-raised/50 hover:text-foreground",
                  )
                }
              >
                <Icon className="size-4" aria-hidden />
                {t(key)}
                {to === "/settings" && <UpdateMark />}
              </NavLink>
            ))}
          </nav>
          <BackgroundWork />
        </aside>
        <div className="flex min-w-0 flex-1 flex-col">
          <SafetyBanner />
          <BuildChangeBanner />
          <LaunchCheckBanner />
          <FirstRunRedirect />
          <main className="flex-1 overflow-y-auto p-6">
            <Outlet />
          </main>
        </div>
      </div>
      <ReShadeAutoFix />
      <AppUpdateDialog />
      <Toaster />
    </MotionConfig>
  );
}
