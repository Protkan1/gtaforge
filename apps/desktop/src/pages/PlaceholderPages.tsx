import { useTranslation } from "react-i18next";
import { ComingIn, PageHeader } from "@/components/PageHeader";

export function InstalledModsPage() {
  const { t } = useTranslation();
  return (
    <PageHeader title={t("installed.title")} description={t("installed.description")}>
      <ComingIn milestone="M2" />
    </PageHeader>
  );
}

export function PacksPage() {
  const { t } = useTranslation();
  return (
    <PageHeader title={t("packs.title")} description={t("packs.description")}>
      <ComingIn milestone="M6" />
    </PageHeader>
  );
}
