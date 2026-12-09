import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { api, QK } from "@/lib/api";
import { useToasts } from "@/store/toast";

/** Start-up: GTAForge moves ReShade to an ASI by itself when it can (A75). */
export function ReShadeAutoFix() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const show = useToasts((s) => s.show);
  const fixed = useQuery({
    queryKey: ["reshade-auto-fix"],
    queryFn: api.reshadeAutoFix,
    retry: false,
    staleTime: Infinity,
  });
  useEffect(() => {
    if (fixed.data === true) {
      show(t("doctor.reshadeFixed"));
      void qc.invalidateQueries({ queryKey: QK.doctor });
    }
  }, [fixed.data, show, t, qc]);
  return null;
}
