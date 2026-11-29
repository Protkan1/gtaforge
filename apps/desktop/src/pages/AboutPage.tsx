import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/PageHeader";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { api, SYSTEM_INFO_KEY } from "@/lib/api";
import { CREDITS, THIRD_PARTY } from "@/lib/licenses";

export function AboutPage() {
  const { t } = useTranslation();
  const info = useQuery({ queryKey: SYSTEM_INFO_KEY, queryFn: api.systemInfo, retry: false });
  const dash = "—";

  const versions: [string, string][] = [
    [t("about.appVersion"), info.data?.appVersion ?? dash],
    [t("about.coreVersion"), info.data?.coreVersion ?? dash],
    [t("system.rpfVersion"), info.data?.rpfVersion ?? dash],
  ];

  return (
    <>
      <PageHeader title={t("about.title")} description={t("about.disclaimer")} />
      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>{t("about.versions")}</CardTitle>
          </CardHeader>
          <CardContent>
            <dl className="divide-y divide-border/60 text-sm">
              {versions.map(([k, v]) => (
                <div key={k} className="flex justify-between py-1.5">
                  <dt className="text-muted-foreground">{k}</dt>
                  <dd className="text-xs tabular-nums">{v}</dd>
                </div>
              ))}
            </dl>
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>{t("about.thirdParty")}</CardTitle>
            <CardDescription>{t("about.thirdPartyHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            <ul className="divide-y divide-border/60 text-sm">
              {THIRD_PARTY.map((c) => (
                <li key={c.name} className="flex justify-between gap-4 py-1.5">
                  <span>{c.name}</span>
                  <span className="text-xs text-muted-foreground">{c.license}</span>
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <CardTitle>{t("about.credits")}</CardTitle>
            <CardDescription>{t("about.creditsHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            <ul className="divide-y divide-border/60 text-sm">
              {CREDITS.map((c) => (
                <li key={c.name} className="flex justify-between gap-4 py-1.5">
                  <span>{c.name}</span>
                  <span className="text-xs text-muted-foreground">{c.license}</span>
                </li>
              ))}
            </ul>
          </CardContent>
        </Card>
      </div>
    </>
  );
}
