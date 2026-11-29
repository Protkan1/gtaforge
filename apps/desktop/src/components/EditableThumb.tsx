import { ImagePlus } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { type ModKind, ModThumb } from "@/components/ModThumb";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { cn } from "@/lib/utils";

/** Thumbnail with a "change picture" button; keeps the user's choice. */
export function EditableThumb({
  modId,
  src,
  kind,
  title,
  model,
  vehicleClass,
  className,
}: {
  modId: string;
  src: string | null;
  kind: ModKind;
  title: string;
  model?: string | undefined;
  vehicleClass?: string | undefined;
  className?: string | undefined;
}) {
  const { t } = useTranslation();
  const [own, setOwn] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <div className={cn("space-y-1", className)}>
      <ModThumb
        src={own ?? src}
        kind={kind}
        title={title}
        model={model}
        vehicleClass={vehicleClass}
      />
      <Button
        size="sm"
        variant="ghost"
        className="h-7 w-full text-xs"
        disabled={busy}
        onClick={() => {
          setBusy(true);
          api
            .modsSetImage(modId)
            .then((url) => {
              if (url) setOwn(url);
            })
            .catch(() => undefined)
            .finally(() => {
              setBusy(false);
            });
        }}
      >
        <ImagePlus aria-hidden />
        {t("mods.changeImage")}
      </Button>
    </div>
  );
}
