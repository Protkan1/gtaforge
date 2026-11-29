import { CarFront, ImagePlus, Package } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { cn } from "@/lib/utils";

export type ModKind = "vehicle" | "other";

const PLACEHOLDER: Record<ModKind, string> = {
  vehicle: "from-sky-600/70 via-indigo-700/70 to-slate-900",
  other: "from-zinc-600/70 via-zinc-700/70 to-zinc-900",
};

/** A mod's picture, or a placeholder by mod type. */
export function ModThumb({
  src,
  kind,
  title,
  className,
}: {
  src: string | null;
  kind: ModKind;
  title: string;
  className?: string;
}) {
  const Icon = kind === "vehicle" ? CarFront : Package;
  return (
    <div
      className={cn("relative aspect-video overflow-hidden rounded-md bg-muted", className)}
      data-testid={src ? "thumb-image" : "thumb-placeholder"}
    >
      {src ? (
        <img src={src} alt={title} className="size-full object-cover" />
      ) : (
        <div
          className={cn(
            "flex size-full items-center justify-center bg-gradient-to-br",
            PLACEHOLDER[kind],
          )}
        >
          <Icon className="size-10 text-white/80" aria-hidden />
        </div>
      )}
    </div>
  );
}

/** Thumbnail with a "change picture" button; keeps the user's choice. */
export function EditableThumb({
  modId,
  src,
  kind,
  title,
  className,
}: {
  modId: string;
  src: string | null;
  kind: ModKind;
  title: string;
  className?: string | undefined;
}) {
  const { t } = useTranslation();
  const [own, setOwn] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <div className={cn("space-y-1", className)}>
      <ModThumb src={own ?? src} kind={kind} title={title} />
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
