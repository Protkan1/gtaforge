import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";

export function PageHeader({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children?: ReactNode;
}) {
  return (
    <header className="mb-6 flex items-start justify-between gap-4">
      <div>
        <h1 className="font-display text-[1.75rem] leading-tight">{title}</h1>
        {description && (
          <p className="mt-1 max-w-2xl text-sm text-muted-foreground">{description}</p>
        )}
      </div>
      {children}
    </header>
  );
}

export function ComingIn({ milestone }: { milestone: string }) {
  const { t } = useTranslation();
  return <Badge variant="outline">{t("common.comingIn", { milestone })}</Badge>;
}
