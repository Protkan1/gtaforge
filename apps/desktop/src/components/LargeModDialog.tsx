import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { STORE_CARD_ID } from "@/components/BackupLocationCard";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import type { Precheck } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { useErrorText } from "@/lib/useErrorText";

/**
 * Asks before unpacking mods larger than 2 GB (A44): their size, the free
 * space in the mod store and, when the store is on another disk than the
 * game, where it could go so large files are linked, not copied (A46).
 * Without enough free space there is nothing to confirm.
 */
export function LargeModDialog({
  check,
  onConfirm,
  onClose,
}: {
  check: Precheck | null;
  onConfirm: (confirmed: string[]) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const large = check?.items.filter((i) => i.needsConfirm) ?? [];
  const failed = check?.items.filter((i) => i.code !== null) ?? [];
  return (
    <Dialog
      open={check !== null}
      title={t("install.large.title")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            disabled={!check?.enoughSpace}
            onClick={() => {
              onConfirm(large.map((i) => i.path));
            }}
          >
            {t("install.large.confirm")}
          </Button>
        </>
      }
    >
      {check && (
        <div className="space-y-3" data-testid="large-mod-dialog">
          {large.length > 0 && <p>{t("install.large.text", { count: large.length })}</p>}
          <ul className="space-y-1">
            {large.map((i) => (
              <li key={i.path} className="flex flex-wrap items-baseline gap-x-2">
                <span className="min-w-0 truncate font-medium">{i.name}</span>
                <span className="tabular-nums">{formatBytes(i.unpacked + (i.nested ?? 0))}</span>
                {(i.nested ?? 0) > 0 && (
                  <span className="w-full text-xs text-muted-foreground" data-testid="large-nested">
                    {t(i.nestedExact ? "install.large.split" : "install.large.splitApprox", {
                      outer: formatBytes(i.unpacked),
                      nested: formatBytes(i.nested ?? 0),
                      count: i.nestedCount ?? 0,
                    })}
                  </span>
                )}
                {i.parts > 1 && (
                  <span className="text-xs text-muted-foreground">
                    {t("install.large.parts", { count: i.parts })}
                  </span>
                )}
              </li>
            ))}
          </ul>
          {failed.map((i) => (
            <p key={i.path} className="text-destructive" role="alert">
              {t("install.large.failed", { name: i.name })} ·{" "}
              {errorText({ code: i.code ?? "E_IO", message: i.message ?? "" })}
            </p>
          ))}
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
            <dt className="text-muted-foreground">{t("install.large.storeDir")}</dt>
            <dd className="break-all font-mono text-xs">{check.storeDir}</dd>
            <dt className="text-muted-foreground">{t("install.large.storeFree")}</dt>
            <dd className="tabular-nums">
              {check.storeFree === null ? "—" : formatBytes(check.storeFree)}
            </dd>
            <dt className="text-muted-foreground">{t("install.large.needed")}</dt>
            <dd className="tabular-nums">{formatBytes(check.needed)}</dd>
          </dl>
          {!check.enoughSpace && (
            <p className="text-destructive" role="alert" data-testid="large-no-space">
              {t("install.large.noSpace")}
            </p>
          )}
          {check.sameDiskSuggestion && (
            <div
              className="space-y-2 rounded-md border border-warning/40 bg-warning/10 p-3 text-warning"
              role="note"
              data-testid="large-same-disk"
            >
              <p>{t("install.large.sameDisk", { path: check.sameDiskSuggestion })}</p>
              <Button asChild size="sm" variant="secondary">
                <Link to={`/settings#${STORE_CARD_ID}`} onClick={onClose}>
                  {t("install.large.moveStore")}
                </Link>
              </Button>
            </div>
          )}
        </div>
      )}
    </Dialog>
  );
}
