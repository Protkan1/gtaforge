import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { api, type LaunchCheck, type LaunchGroup, QK } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";
import { useLaunchCheck } from "@/lib/useLaunchCheck";

function Files({ group }: { group: LaunchGroup }) {
  const { t } = useTranslation();
  return (
    <details className="text-xs text-muted-foreground">
      <summary className="cursor-pointer">
        {t("doctor.launch.files", { count: group.files.length })}
      </summary>
      <ul className="mt-1 max-h-40 overflow-y-auto font-mono break-all">
        {group.files.map((f) => (
          <li key={f}>{f}</li>
        ))}
      </ul>
    </details>
  );
}

/** Doctor: "Oyun açılmıyor" (docs/launch-check.md). */
export function LaunchCheckCard() {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const qc = useQueryClient();
  const state = useLaunchCheck();
  const step = useMutation({
    mutationFn: (what: "next" | "opened" | "stop") =>
      what === "next"
        ? api.launchCheckNext()
        : what === "opened"
          ? api.launchCheckOpened()
          : api.launchCheckStop(),
    onSuccess: (r: LaunchCheck) => {
      qc.setQueryData(QK.launchCheck, r);
    },
    onSettled: () => {
      for (const key of [QK.doctor, QK.deps]) void qc.invalidateQueries({ queryKey: key });
    },
  });
  const s = state.data;
  const last = s?.off[s.off.length - 1];
  const button = (
    what: "next" | "opened" | "stop",
    label: string,
    variant: "default" | "secondary" | "ghost",
  ) => (
    <Button
      size="sm"
      variant={variant}
      disabled={step.isPending}
      onClick={() => {
        step.mutate(what);
      }}
    >
      {label}
    </Button>
  );
  const culprit = s?.outcome?.culprit;
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("doctor.launch.title")}</CardTitle>
      </CardHeader>
      <CardContent className="space-y-3 text-sm" data-testid="launch-check">
        {s?.waiting && (
          <p role="status" className="text-warning">
            {t("doctor.launch.waiting")}
          </p>
        )}
        {s?.error && (
          <p role="alert" className="text-destructive">
            {errorText({ code: s.error, message: "" })}
          </p>
        )}
        {s?.outcome ? (
          <>
            {culprit ? (
              <>
                <p className="font-medium">
                  {t("doctor.launch.culprit", { name: t(`doctor.launch.layer.${culprit.layer}`) })}
                </p>
                <p>{t(`doctor.launch.advice.${culprit.layer}`)}</p>
                <Files group={culprit} />
              </>
            ) : (
              <p>{t("doctor.launch.elsewhere")}</p>
            )}
            {!s.waiting && <p className="text-muted-foreground">{t("doctor.launch.restored")}</p>}
            <div className="flex gap-2">
              {button("stop", t("doctor.launch.close"), "secondary")}
              {!s.waiting && button("next", t("doctor.launch.again"), "ghost")}
            </div>
          </>
        ) : last ? (
          <>
            <p className="font-medium">
              {t("doctor.launch.off", { name: t(`doctor.launch.layer.${last.layer}`) })}
            </p>
            <Files group={last} />
            <p>{t("doctor.launch.question")}</p>
            <div className="flex flex-wrap gap-2">
              {button("opened", t("doctor.launch.yes"), "default")}
              {button("next", t("doctor.launch.no"), "secondary")}
              {button("stop", t("doctor.launch.giveUp"), "ghost")}
            </div>
          </>
        ) : (
          !s?.waiting && (
            <>
              <p className="text-muted-foreground">{t("doctor.launch.intro")}</p>
              {button("next", t("doctor.launch.start"), "secondary")}
            </>
          )
        )}
        {step.error && (
          <p role="alert" className="text-destructive">
            {errorText(step.error)}
          </p>
        )}
      </CardContent>
    </Card>
  );
}
