import { Package } from "lucide-react";
import { Plate } from "@/components/Plate";
import { Silhouette } from "@/components/Silhouette";
import { cn } from "@/lib/utils";
import { shapeOf } from "@/lib/vehicleShape";

export type ModKind = "vehicle" | "other";

/** Stable hue (0–359) from a model name, so each car keeps its own tone. */
function hueOf(name: string): number {
  let h = 5381;
  for (const ch of name.toLowerCase()) h = ((h << 5) + h + ch.charCodeAt(0)) >>> 0;
  return h % 360;
}

/**
 * A mod's picture or, without one, a placeholder: a tone derived from the
 * model name, a silhouette by vehicle class and (large only) the plate.
 */
export function ModThumb({
  src,
  kind,
  title,
  model,
  vehicleClass,
  size = "lg",
  className,
}: {
  src: string | null;
  kind: ModKind;
  title: string;
  model?: string | undefined;
  vehicleClass?: string | undefined;
  size?: "sm" | "lg";
  className?: string | undefined;
}) {
  const hue = String(hueOf(model ?? title));
  return (
    <div
      className={cn(
        "relative aspect-video overflow-hidden bg-raised",
        size === "lg" ? "rounded-lg" : "rounded-md",
        className,
      )}
      data-testid={src ? "thumb-image" : "thumb-placeholder"}
    >
      {src ? (
        <img src={src} alt={title} className="size-full object-cover" />
      ) : (
        <div
          className="flex size-full flex-col items-center justify-center gap-1"
          style={{
            background: `linear-gradient(160deg, hsl(${hue} 26% 27%), hsl(${hue} 20% 13%))`,
          }}
        >
          {kind === "vehicle" ? (
            <Silhouette shape={shapeOf(vehicleClass)} ink={`hsl(${hue} 18% 9% / 0.9)`} />
          ) : (
            <Package className="size-8 text-white/60" aria-hidden />
          )}
          {size === "lg" && model && <Plate name={model} size="sm" />}
        </div>
      )}
    </div>
  );
}
