import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useLaunchCheck } from "@/lib/useLaunchCheck";

/** On every page while tools are off for the "Oyun açılmıyor" helper. */
export function LaunchCheckBanner() {
  const { t } = useTranslation();
  const { data } = useLaunchCheck();
  if (!data || (!data.waiting && data.off.length === 0)) return null;
  return (
    <div
      role="status"
      data-testid="launch-check-banner"
      className="flex items-center justify-between gap-4 border-b border-warning/40 bg-warning/10 px-4 py-2 text-sm text-warning"
    >
      <span>{t(data.waiting ? "doctor.launch.bannerWaiting" : "doctor.launch.banner")}</span>
      <Link to="/doctor" className="shrink-0 underline">
        {t("doctor.launch.toDoctor")}
      </Link>
    </div>
  );
}
