import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { RefreshCcwDot } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { api, QK } from "@/lib/api";

/** Persistent warning after a game update (spec §8), until acknowledged. */
export function BuildChangeBanner() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const info = useQuery({ queryKey: QK.systemInfo, queryFn: api.systemInfo, retry: false });
  const ack = useMutation({
    mutationFn: api.ackBuildChange,
    onSuccess: () => {
      for (const key of [QK.systemInfo, QK.doctor]) void qc.invalidateQueries({ queryKey: key });
    },
  });
  const change = info.data?.buildChange;
  if (!change) return null;
  return (
    <div
      role="status"
      aria-label="build-change"
      className="flex items-center justify-between gap-3 border-b border-destructive/30 bg-destructive/10 px-5 py-2 text-xs text-destructive"
    >
      <p className="flex items-center gap-2">
        <RefreshCcwDot className="size-3.5 shrink-0" aria-hidden />
        {t("banner.buildChanged", { from: change.from, to: change.to })}
      </p>
      <Button
        size="sm"
        variant="ghost"
        onClick={() => {
          ack.mutate();
        }}
      >
        {t("banner.buildChangedAck")}
      </Button>
    </div>
  );
}
