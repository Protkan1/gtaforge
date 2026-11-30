import { useTranslation } from "react-i18next";
import { cn } from "@/lib/utils";

/** "gfdup01 → gfdupbmw": the car is installed under a new name. */
export function Renamed({
  pairs,
  className,
}: {
  pairs: { from: string | null; name: string }[];
  className?: string | undefined;
}) {
  const { t } = useTranslation();
  const renamed = pairs.filter((p): p is { from: string; name: string } => p.from !== null);
  if (renamed.length === 0) return null;
  return (
    <p className={cn("truncate text-xs text-warning", className)} data-testid="renamed">
      {renamed.map((p) => t("report.renamed", { from: p.from, to: p.name })).join(", ")}
    </p>
  );
}
