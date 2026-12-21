import { useMutation, useQuery } from "@tanstack/react-query";
import { Package } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { NoteBox } from "@/components/ui/note";
import { api } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

/**
 * M7a: the Garage's mods as a pack. Only a list goes into the file (name,
 * version, archive, sha256, choices, model names, link; A121): never the
 * mods' files. A missing link can be typed and is remembered per mod.
 */
export function PackExportButton() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button
        size="sm"
        variant="secondary"
        data-testid="pack-export-open"
        onClick={() => {
          setOpen(true);
        }}
      >
        <Package aria-hidden />
        {t("pack.exportButton")}
      </Button>
      {open && (
        <PackExportDialog
          onClose={() => {
            setOpen(false);
          }}
        />
      )}
    </>
  );
}

function PackExportDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const list = useQuery({ queryKey: ["packPreview"], queryFn: api.packPreview });
  const [name, setName] = useState(t("pack.defaultName"));
  const [off, setOff] = useState<string[]>([]);
  const [links, setLinks] = useState<Record<string, string>>({});
  const save = useMutation({
    mutationFn: async () => {
      const ids = (list.data ?? []).map((m) => m.id).filter((id) => !off.includes(id));
      for (const [id, link] of Object.entries(links)) {
        await api.packSetLink(id, link.trim() === "" ? null : link);
      }
      return api.packExport(name, ids);
    },
  });
  const mods = list.data ?? [];
  const chosen = mods.filter((m) => !off.includes(m.id)).length;
  return (
    <Dialog
      open
      title={t("pack.exportTitle")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("pack.cancel")}
          </Button>
          <Button
            disabled={chosen === 0 || save.isPending || name.trim() === ""}
            onClick={() => {
              save.mutate();
            }}
          >
            {t("pack.save", { count: chosen })}
          </Button>
        </>
      }
    >
      <div className="space-y-3 text-sm" data-testid="pack-export">
        <p className="text-muted-foreground">{t("pack.exportHint")}</p>
        <label className="block">
          <span className="font-medium">{t("pack.name")}</span>
          <input
            className="mt-1 w-full rounded-md border bg-background px-2 py-1"
            value={name}
            onChange={(e) => {
              setName(e.target.value);
            }}
          />
        </label>
        {list.isPending && <p className="text-muted-foreground">{t("pack.loading")}</p>}
        {list.error && <NoteBox level="blocker">{errorText(list.error)}</NoteBox>}
        {save.data && <NoteBox level="info">{t("pack.saved", { path: save.data })}</NoteBox>}
        {save.error && <NoteBox level="blocker">{errorText(save.error)}</NoteBox>}
        <ul className="max-h-[50vh] divide-y overflow-y-auto">
          {mods.map((m) => (
            <li key={m.id} className="space-y-1 py-2">
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={!off.includes(m.id)}
                  onChange={(e) => {
                    const on = e.target.checked;
                    setOff((o) => (on ? o.filter((x) => x !== m.id) : [...o, m.id]));
                  }}
                />
                <span className="font-medium">{m.title}</span>
                {!m.enabled && (
                  <span className="text-xs text-muted-foreground">{t("pack.disabled")}</span>
                )}
              </label>
              <input
                className="w-full rounded-md border bg-background px-2 py-1 text-xs"
                placeholder={t("pack.linkPlaceholder")}
                aria-label={t("pack.linkFor", { name: m.title })}
                value={links[m.id] ?? m.link ?? ""}
                onChange={(e) => {
                  const v = e.target.value;
                  setLinks((l) => ({ ...l, [m.id]: v }));
                }}
              />
            </li>
          ))}
        </ul>
      </div>
    </Dialog>
  );
}
