import { MotionConfig } from "motion/react";
import { useTranslation } from "react-i18next";
import { NavLink, Outlet } from "react-router";
import { cn } from "@/lib/utils";
import { BuildChangeBanner } from "./BuildChangeBanner";
import { FirstRunRedirect } from "./FirstRunRedirect";
import { NAV_ITEMS } from "./nav";
import { useSettings } from "@/store/settings";
import { SafetyBanner } from "./SafetyBanner";
import { ReShadeAutoFix } from "./ReShadeAutoFix";
import { Toaster } from "./Toaster";

export function Layout() {
  const { t } = useTranslation();
  const reduce = useSettings((s) => s.reduceMotion);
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
              </NavLink>
            ))}
          </nav>
        </aside>
        <div className="flex min-w-0 flex-1 flex-col">
          <SafetyBanner />
          <BuildChangeBanner />
          <FirstRunRedirect />
          <main className="flex-1 overflow-y-auto p-6">
            <Outlet />
          </main>
        </div>
      </div>
      <ReShadeAutoFix />
      <Toaster />
    </MotionConfig>
  );
}
