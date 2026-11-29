import { useQuery } from "@tanstack/react-query";
import { Check, Cpu, Minus } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { api, SYSTEM_INFO_KEY, type RpfCapabilities } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

function Row({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-4 py-1.5 text-sm">
      <span className="text-muted-foreground">{label}</span>
      <span className="text-xs tabular-nums">{value}</span>
    </div>
  );
}

const CAPABILITY_KEYS: readonly (keyof RpfCapabilities)[] = [
  "readOpen",
  "writeOpen",
  "readEncrypted",
  "writeEncrypted",
];

/** RPF library version and capabilities, plus the detected game build. */
export function SystemStatusCard() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const info = useQuery({ queryKey: SYSTEM_INFO_KEY, queryFn: api.systemInfo, retry: false });
  const data = info.data;

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Cpu className="size-4 text-primary" aria-hidden />
          {t("system.title")}
        </CardTitle>
      </CardHeader>
      <CardContent>
        {info.error && (
          <p role="alert" className="mb-4 text-sm text-destructive">
            {errorText(info.error)}
          </p>
        )}
        {data && (
          <div className="divide-y divide-border/60">
            <Row label={t("system.rpfVersion")} value={data.rpfVersion} />
            <Row
              label={t("system.gameBuild")}
              value={
                data.game ? (
                  `${data.game.edition} · ${data.game.build !== null ? String(data.game.build) : "?"}`
                ) : (
                  <Badge variant="outline">{t("system.gameNotDetected")}</Badge>
                )
              }
            />
            {CAPABILITY_KEYS.map((key) => (
              <Row
                key={key}
                label={t(`system.capabilities.${key}`)}
                value={
                  data.rpfCapabilities[key] ? (
                    <Check className="size-4 text-success" aria-label={t("common.yes")} />
                  ) : (
                    <Minus className="size-4 text-muted-foreground" aria-label={t("common.no")} />
                  )
                }
              />
            ))}
          </div>
        )}
      </CardContent>
    </Card>
  );
}
