import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { api, QK } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

/** Settings → Gelişmiş: automatic game-limit management (A32), on by default. */
export function AdvancedCard() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const setting = useQuery({ queryKey: QK.limitsSetting, queryFn: api.limitsSetting });
  const [message, setMessage] = useState<string | null>(null);
  const change = useMutation({
    mutationFn: (managed: boolean) => api.limitsSetManaged(managed),
    onMutate: () => {
      setMessage(null);
    },
    onSuccess: (s, managed) => {
      qc.setQueryData(QK.limitsSetting, s);
      if (!managed && setting.data?.installed) setMessage(t("settings.manageLimitsOff"));
      for (const key of [QK.doctor, QK.installed]) void qc.invalidateQueries({ queryKey: key });
    },
  });
  const managed = change.isPending ? change.variables : (setting.data?.managed ?? true);
  const reshade = useQuery({ queryKey: QK.reshadeAuto, queryFn: api.reshadeAutoSetting });
  const setReshade = useMutation({
    mutationFn: (on: boolean) => api.reshadeSetAuto(on),
    onSuccess: (on) => {
      qc.setQueryData(QK.reshadeAuto, on);
      void qc.invalidateQueries({ queryKey: QK.doctor });
    },
  });
  const reshadeOn = setReshade.isPending ? setReshade.variables : (reshade.data ?? true);

  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("settings.advanced")}</CardTitle>
        <CardDescription>{t("settings.manageLimitsHint")}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-2">
        <label className="inline-flex cursor-pointer items-center gap-3 text-sm">
          <input
            type="checkbox"
            className="size-4 accent-primary"
            checked={managed}
            disabled={!setting.data || change.isPending}
            onChange={(e) => {
              change.mutate(e.target.checked);
            }}
          />
          {t("settings.manageLimits")}
        </label>
        <label className="flex cursor-pointer items-center gap-3 text-sm">
          <input
            type="checkbox"
            className="size-4 accent-primary"
            checked={reshadeOn}
            disabled={reshade.data === undefined || setReshade.isPending}
            onChange={(e) => {
              setReshade.mutate(e.target.checked);
            }}
          />
          {t("settings.reshadeAuto")}
        </label>
        <p className="text-xs text-muted-foreground">{t("settings.reshadeAutoHint")}</p>
        {message && (
          <p className="text-sm text-success" role="status">
            {message}
          </p>
        )}
        {change.error && (
          <p className="text-sm text-destructive" role="alert">
            {errorText(change.error)}
          </p>
        )}
      </CardContent>
    </Card>
  );
}
