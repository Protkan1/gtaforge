import { useTranslation } from "react-i18next";
import { AdvancedCard } from "@/components/AdvancedCard";
import { AppUpdateCard } from "@/components/AppUpdateCard";
import { BackupLocationCard } from "@/components/BackupLocationCard";
import { RollbackCard } from "@/components/RollbackCard";
import { PageHeader } from "@/components/PageHeader";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { LANGUAGES, type Language } from "@/i18n";
import { cn } from "@/lib/utils";
import { useSettings } from "@/store/settings";

const LANGUAGE_LABELS: Record<Language, string> = { tr: "Türkçe", en: "English" };

export function SettingsPage() {
  const { t, i18n } = useTranslation();
  const language = useSettings((s) => s.language);
  const setLanguage = useSettings((s) => s.setLanguage);
  const reduceMotion = useSettings((s) => s.reduceMotion);
  const setReduceMotion = useSettings((s) => s.setReduceMotion);

  const choose = (lng: Language) => {
    setLanguage(lng);
    void i18n.changeLanguage(lng);
  };

  return (
    <>
      <PageHeader title={t("settings.title")} />
      <div className="grid max-w-3xl gap-4">
        <Card>
          <CardHeader>
            <CardTitle>{t("settings.language")}</CardTitle>
            <CardDescription>{t("settings.languageHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            <div role="radiogroup" aria-label={t("settings.language")} className="flex gap-2">
              {LANGUAGES.map((lng) => (
                <button
                  key={lng}
                  role="radio"
                  aria-checked={language === lng}
                  onClick={() => {
                    choose(lng);
                  }}
                  className={cn(
                    "rounded-md border px-4 py-2 text-sm transition-colors",
                    language === lng
                      ? "border-primary bg-primary/15 text-foreground"
                      : "text-muted-foreground hover:bg-accent",
                  )}
                >
                  {LANGUAGE_LABELS[lng]}
                </button>
              ))}
            </div>
          </CardContent>
        </Card>

        <AppUpdateCard />

        <RollbackCard />

        <BackupLocationCard />

        <BackupLocationCard which="store" />

        <Card>
          <CardHeader>
            <CardTitle>{t("settings.motion")}</CardTitle>
            <CardDescription>{t("settings.motionHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            <label className="inline-flex cursor-pointer items-center gap-3 text-sm">
              <input
                type="checkbox"
                className="size-4 accent-primary"
                checked={reduceMotion}
                onChange={(e) => {
                  setReduceMotion(e.target.checked);
                }}
              />
              {t("settings.reduceMotion")}
            </label>
          </CardContent>
        </Card>

        <AdvancedCard />

        <Card>
          <CardHeader>
            <CardTitle>{t("settings.logs")}</CardTitle>
            <CardDescription>{t("settings.logsHint")}</CardDescription>
          </CardHeader>
        </Card>
      </div>
    </>
  );
}
