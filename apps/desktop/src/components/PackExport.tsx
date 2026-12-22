import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Package, Search } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { NoteBox } from "@/components/ui/note";
import { api, QK } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

/**
 * M7a: the Garage's mods as a pack. Only a list goes into the file (name,
 * version, archive, sha256, choices, model names, link; A121): never the
 * mods' files. A missing link can be typed and is remembered per mod.
 */
export function PackExportButton() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const qc = useQueryClient();
  const [saved, setSaved] = useState<string | null>(null);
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
          onSaved={(path) => {
            setSaved(path);
            void qc.invalidateQueries({ queryKey: QK.packs });
            setOpen(false);
          }}
        />
      )}
      {saved && (
        <span className="flex items-center gap-2 text-sm" data-testid="pack-saved">
          {t("pack.savedShort", { name: saved.split(/[\\/]/).pop() ?? saved })}
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              void api.packReveal(saved).catch(() => undefined);
            }}
          >
            {t("pack.openFolder")}
          </Button>
        </span>
      )}
    </>
  );
}

function PackExportDialog({
  onClose,
  onSaved,
}: {
  onClose: () => void;
  onSaved: (path: string) => void;
}) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const list = useQuery({ queryKey: ["packPreview"], queryFn: api.packPreview });
  const [name, setName] = useState(t("pack.defaultName"));
  // Ticks the user changed; the rest follow the default (on, off when the
  // mod is disabled in the Garage).
  const [sel, setSel] = useState<Record<string, boolean>>({});
  const [query, setQuery] = useState("");
  const isOn = (m: { id: string; enabled: boolean }) => sel[m.id] ?? m.enabled;
  const [links, setLinks] = useState<Record<string, string>>({});
  const save = useMutation({
    mutationFn: async () => {
      const ids = (list.data ?? []).filter(isOn).map((m) => m.id);
      for (const [id, link] of Object.entries(links)) {
        await api.packSetLink(id, link.trim() === "" ? null : link);
      }
      return api.packExport(name, ids);
    },
    onSuccess: (path) => {
      if (path) onSaved(path);
    },
  });
  const mods = list.data ?? [];
  const q = query.trim().toLowerCase();
  const shown = q
    ? mods.filter((m) => m.title.toLowerCase().includes(q) || m.archive.toLowerCase().includes(q))
    : mods;
  const chosen = mods.filter(isOn).length;
  const setAll = (on: boolean) => {
    setSel((old) => ({ ...old, ...Object.fromEntries(shown.map((m) => [m.id, on])) }));
  };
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
        {mods.length > 0 && (
          <div className="space-y-2">
            <div className="flex items-center justify-between gap-2">
              <span className="font-medium" data-testid="pack-count">
                {t("pack.count", { chosen, total: mods.length })}
              </span>
              <span className="flex gap-2">
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setAll(true);
                  }}
                >
                  {t("pack.selectAll")}
                </Button>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setAll(false);
                  }}
                >
                  {t("pack.selectNone")}
                </Button>
              </span>
            </div>
            <label className="flex items-center gap-2 rounded-md border bg-background px-2 py-1">
              <Search className="size-4 text-muted-foreground" aria-hidden />
              <input
                className="w-full bg-transparent outline-none"
                placeholder={t("pack.search")}
                aria-label={t("pack.search")}
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                }}
              />
            </label>
          </div>
        )}
        <ul className="max-h-[50vh] divide-y overflow-y-auto">
          {shown.map((m) => (
            <li key={m.id} className="space-y-1 py-2">
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={isOn(m)}
                  onChange={(e) => {
                    const on = e.target.checked;
                    setSel((old) => ({ ...old, [m.id]: on }));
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
