import { UploadCloud } from "lucide-react";
import { useTranslation } from "react-i18next";
import { ComingIn, PageHeader } from "@/components/PageHeader";

export function InstallPage() {
  const { t } = useTranslation();
  return (
    <>
      <PageHeader title={t("install.title")} description={t("install.description")}>
        <ComingIn milestone="M2" />
      </PageHeader>
      <div
        aria-disabled
        className="flex h-64 flex-col items-center justify-center gap-3 rounded-lg border-2 border-dashed border-border text-muted-foreground"
      >
        <UploadCloud className="size-10" aria-hidden />
        <p className="text-sm">{t("install.dropzone")}</p>
        <p className="text-xs">zip · 7z · rar · klasör</p>
      </div>
    </>
  );
}
