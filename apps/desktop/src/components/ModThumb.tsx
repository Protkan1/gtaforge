import { FileCode2, Map as MapIcon, Package } from "lucide-react";
import { Plate } from "@/components/Plate";
import { Silhouette } from "@/components/Silhouette";
import { cn } from "@/lib/utils";
import { shapeOf } from "@/lib/vehicleShape";

export type ModKind = "vehicle" | "script" | "map" | "other";

/** Stable hue (0–359) from a model name, so each car keeps its own tone. */
function hueOf(name: string): number {
  let h = 5381;
  for (const ch of name.toLowerCase()) h = ((h << 5) + h + ch.charCodeAt(0)) >>> 0;
  return h % 360;
}

/**
 * A mod's picture or, without one, a placeholder: a tone derived from the
 * model name and a silhouette by vehicle class. The first model's plate is
 * shown on the picture (the only place a card shows it); "+N" counts the
 * other models.
 */
export function ModThumb({
  src,
  kind,
  title,
  models = [],
  vehicleClass,
  size = "lg",
  className,
}: {
  src: string | null;
  kind: ModKind;
  title: string;
  models?: string[];
  vehicleClass?: string | undefined;
  size?: "sm" | "lg";
  className?: string | undefined;
}) {
  const first = models[0];
  const hue = String(hueOf(first ?? title));
  const plate = first && (
    <span className="flex items-center gap-1">
      <Plate name={first} size="sm" inlineNote={false} />
      {models.length > 1 && (
        <span className="rounded-sm bg-black/45 px-1 text-[11px] text-white/90">
          +{models.length - 1}
        </span>
      )}
    </span>
  );
  return (
    <div
      className={cn(
        "group relative aspect-video shrink-0 overflow-hidden bg-raised",
        size === "lg" ? "rounded-lg" : "rounded-md",
        className,
      )}
      data-testid={src ? "thumb-image" : "thumb-placeholder"}
    >
      {src ? (
        <>
          <img src={src} alt={title} className="size-full object-cover" />
          {plate && <span className="absolute bottom-2 left-2">{plate}</span>}
        </>
      ) : (
        <div
          className={cn(
            "flex size-full flex-col items-center justify-center",
            size === "lg" ? "gap-1.5" : "gap-0.5",
          )}
          style={{
            background: `linear-gradient(160deg, hsl(${hue} 26% 27%), hsl(${hue} 20% 13%))`,
          }}
        >
          {kind === "vehicle" ? (
            <Silhouette
              shape={shapeOf(vehicleClass)}
              ink={`hsl(${hue} 18% 9% / 0.9)`}
              className={size === "lg" ? "w-[82%]" : "w-[62%]"}
            />
          ) : kind === "script" ? (
            <FileCode2 className="size-8 text-white/60" aria-hidden data-testid="script-icon" />
          ) : kind === "map" ? (
            <MapIcon className="size-8 text-white/60" aria-hidden data-testid="map-icon" />
          ) : (
            <Package className="size-8 text-white/60" aria-hidden />
          )}
          {plate}
        </div>
      )}
    </div>
  );
}
