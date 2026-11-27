import { useTranslation } from "react-i18next";
import { EngineStatusCard } from "@/components/EngineStatusCard";
import { ComingIn, PageHeader } from "@/components/PageHeader";
import { Card, CardHeader, CardTitle } from "@/components/ui/card";

export function DoctorPage() {
  const { t } = useTranslation();
  return (
    <>
      <PageHeader title={t("doctor.title")} description={t("doctor.description")} />
      <div className="grid gap-4 lg:grid-cols-2">
        <EngineStatusCard />
        <Card>
          <CardHeader>
            <div className="flex items-center justify-between">
              <CardTitle>{t("doctor.gameChecks")}</CardTitle>
              <ComingIn milestone="M1" />
            </div>
          </CardHeader>
        </Card>
      </div>
    </>
  );
}
