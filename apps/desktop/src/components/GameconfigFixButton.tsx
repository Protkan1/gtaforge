import { useMutation } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { api } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

/**
 * Doctor: puts extra or broken gameconfigs aside and installs the right one,
 * after showing what will move; or puts the last ones back.
 */
export function GameconfigFixButton({ restore, onDone }: { restore: boolean; onDone: () => void }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const undo = useMutation({ mutationFn: api.gameconfigFixUndo, onSettled: onDone });
  const preview = useMutation({ mutationFn: api.gameconfigFixPreview });
  const fix = useMutation({
    mutationFn: api.gameconfigFix,
    onSuccess: () => {
      preview.reset();
    },
    onSettled: onDone,
  });
  const p = preview.data;
  const outside = undo.error ?? preview.error;
  return (
    <div className="flex shrink-0 flex-col items-end gap-1">
      <Button
        size="sm"
        variant="secondary"
        disabled={undo.isPending || preview.isPending}
        onClick={() => {
          if (restore) undo.mutate();
          else {
            fix.reset();
            preview.mutate();
          }
        }}
      >
        {t(restore ? "doctor.fix.restoreGameconfig" : "doctor.fix.fixGameconfig")}
      </Button>
      {outside && (
        <p role="alert" className="max-w-xs text-xs text-destructive">
          {errorText(outside)}
        </p>
      )}
      <Dialog
        open={p !== undefined}
        title={t("doctor.gameconfigFix.title")}
        onClose={() => {
          if (!fix.isPending) preview.reset();
        }}
        footer={
          <>
            <Button
              variant="ghost"
              disabled={fix.isPending}
              onClick={() => {
                preview.reset();
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              disabled={fix.isPending}
              onClick={() => {
                fix.mutate();
              }}
            >
              {fix.isPending ? t("common.working") : t("doctor.fix.fixGameconfig")}
            </Button>
          </>
        }
      >
        <p className="text-sm">{t("doctor.gameconfigFix.aside")}</p>
        <ul className="my-3 space-y-1.5" data-testid="gameconfig-aside">
          {p?.aside.map((a) => (
            <li key={a.path} className="flex items-baseline justify-between gap-4 text-sm">
              <span className="font-mono text-xs break-all">{a.path}</span>
              <span className="shrink-0 text-xs text-muted-foreground">
                {t(`doctor.gameconfigFix.fault.${a.fault}`)}
              </span>
            </li>
          ))}
        </ul>
        <p className="text-sm">
          {p?.install
            ? t(`doctor.gameconfigFix.install.${p.install}`)
            : t("doctor.gameconfigFix.keep", { path: p?.keep ?? "" })}
        </p>
        {fix.error && (
          <p role="alert" className="mt-3 text-sm text-destructive">
            {errorText(fix.error)}
          </p>
        )}
      </Dialog>
    </div>
  );
}
