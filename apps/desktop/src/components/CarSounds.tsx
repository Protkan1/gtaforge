import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { api, QK, type CarSound, type InstalledSound, type SoundAssignment } from "@/lib/api";
import { soundTitle, useCarSounds } from "@/lib/carSounds";
import { useErrorText } from "@/lib/useErrorText";

const carKey = (c: CarSound) => `${c.modId}#${String(c.partIndex)}#${c.model}`;

type BaseSounds = { name: string; models: string[] }[];

/** The options of a sound picker: the add-on sounds, then the game's own
 * sounds by vehicle class (A118). `skip` is the car's sound now. */
function SoundOptions({
  addons,
  base,
  skip,
}: {
  addons: InstalledSound[];
  base: BaseSounds;
  skip?: string;
}) {
  const { t } = useTranslation();
  const own = (n: string) => n.toLowerCase() !== (skip ?? "").toLowerCase();
  return (
    <>
      {addons.length > 0 && (
        <optgroup label={t("sounds.groupAddons")}>
          {addons
            .filter((s) => own(s.name))
            .map((s) => (
              <option key={s.name} value={s.name}>
                {soundTitle(s.name, s.modName)}
              </option>
            ))}
        </optgroup>
      )}
      {base.map((c) => (
        <optgroup key={c.name} label={t("sounds.groupBase", { group: c.name })}>
          {c.models.filter(own).map((m) => (
            <option key={m} value={m}>
              {m}
            </option>
          ))}
        </optgroup>
      ))}
    </>
  );
}

const assignment = (c: CarSound, sound: string | null): SoundAssignment => ({
  modId: c.modId,
  partIndex: c.partIndex,
  model: c.model,
  sound,
});

/** Sets sounds; refreshes the list and reports in plain words. */
function useSetSounds(onMessage: (text: string) => void, done?: () => void) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (list: SoundAssignment[]) => api.soundsSet(list),
    onSuccess: (_tx, list) => {
      const first = list[0];
      onMessage(
        list.length === 1 && first?.sound === null
          ? t("sounds.backMsg", { name: first.model })
          : t("sounds.appliedMsg", { count: list.length, sound: first?.sound ?? "" }),
      );
      done?.();
      void qc.invalidateQueries({ queryKey: QK.sounds });
    },
  });
}

/** The chosen sound's archive name, small, under the box; wraps, never
 * widens the panel. */
function ArchiveLine({ name }: { name: string | undefined }) {
  if (!name) return null;
  return (
    <span
      className="block w-full min-w-0 break-all text-xs text-muted-foreground"
      data-testid="sound-archive"
    >
      {name}
    </span>
  );
}

/** The small line on a car's card: "Ses: adder". */
export function CarSoundLine({ cars }: { cars: CarSound[] }) {
  const { t } = useTranslation();
  if (cars.length === 0) return null;
  return (
    <p className="truncate text-xs text-muted-foreground" data-testid="card-sound">
      {cars
        .map((c) =>
          cars.length > 1 ? `${c.model}: ${c.sound}` : t("sounds.line", { sound: c.sound }),
        )
        .join(" · ")}
      {cars.some((c) => c.soundMissing) && (
        <span className="text-warning"> · {t("sounds.missingShort")}</span>
      )}
    </p>
  );
}

/** In a car's Details: its sound, a change, and back to its own sound. */
export function CarSoundPicker({
  cars,
  busy,
  onMessage,
}: {
  cars: CarSound[];
  busy: boolean;
  onMessage: (text: string) => void;
}) {
  const { t } = useTranslation();
  const errorText = useErrorText();
  const view = useCarSounds();
  const sounds = view.data?.sounds ?? [];
  const base = view.data?.baseSounds ?? [];
  const set = useSetSounds(onMessage);
  const [picked, setPicked] = useState<Record<string, string>>({});
  if (cars.length === 0) return null;
  return (
    <div className="min-w-0 space-y-2" data-testid="details-sound">
      <p className="text-sm text-muted-foreground">{t("sounds.detailsTitle")}</p>
      {cars.map((c) => {
        const choice = picked[carKey(c)] ?? "";
        return (
          <div key={carKey(c)} className="space-y-1 text-sm">
            <p>
              {cars.length > 1 && <span className="font-mono text-xs">{c.model}: </span>}
              <span className="font-mono">{c.sound}</span>{" "}
              <span className="text-xs text-muted-foreground">
                (
                {c.sound === c.original
                  ? t("sounds.own")
                  : t("sounds.originalWas", { sound: c.original })}
                )
              </span>
            </p>
            {c.soundMissing && <p className="text-xs text-warning">{t("sounds.missing")}</p>}
            {!c.changeable ? (
              <p className="text-xs text-muted-foreground" data-testid="sound-fixed">
                {t("sounds.fixed")}
              </p>
            ) : sounds.length === 0 && base.length === 0 ? (
              <p className="text-xs text-muted-foreground">{t("sounds.none")}</p>
            ) : (
              <div className="flex min-w-0 flex-wrap items-center gap-2">
                {c.addonBlocked && (
                  <p className="w-full text-xs text-muted-foreground" data-testid="sound-blocked">
                    {t("sounds.blocked")}
                  </p>
                )}
                <select
                  className="w-full min-w-0 max-w-full truncate rounded border bg-background px-2 py-1 text-xs sm:w-auto sm:max-w-xs"
                  value={choice}
                  disabled={busy || set.isPending}
                  aria-label={t("sounds.pick")}
                  data-testid="details-sound-select"
                  onChange={(e) => {
                    setPicked((p) => ({ ...p, [carKey(c)]: e.target.value }));
                  }}
                >
                  <option value="">{t("sounds.pickNone")}</option>
                  <SoundOptions addons={c.addonBlocked ? [] : sounds} base={base} skip={c.sound} />
                </select>
                <Button
                  size="sm"
                  disabled={busy || set.isPending || choice === ""}
                  onClick={() => {
                    set.mutate([assignment(c, choice)]);
                  }}
                >
                  {t("sounds.applyOne")}
                </Button>
                <ArchiveLine name={sounds.find((s) => s.name === choice)?.modName} />
              </div>
            )}
            {c.changeable && c.sound !== c.original && (
              <Button
                size="sm"
                variant="ghost"
                disabled={busy || set.isPending}
                data-testid="sound-back"
                onClick={() => {
                  set.mutate([assignment(c, null)]);
                }}
              >
                {t("sounds.back")}
              </Button>
            )}
          </div>
        );
      })}
      {set.isPending && (
        <p className="text-xs text-muted-foreground" role="status">
          {t("sounds.working")}
        </p>
      )}
      {set.error && (
        <p role="alert" className="text-xs text-destructive">
          {errorText(set.error)}
        </p>
      )}
    </div>
  );
}

/** The bulk change: a separate, simple window. Tick cars, pick a sound,
 * apply in one step; the last bulk change is undone in one step. */
export function CarSoundsDialog({
  open,
  busy,
  onClose,
  onMessage,
}: {
  open: boolean;
  busy: boolean;
  onClose: () => void;
  onMessage: (text: string) => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const errorText = useErrorText();
  const view = useCarSounds();
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [sound, setSound] = useState("");
  const apply = useSetSounds(onMessage, () => {
    setPicked(new Set());
  });
  const undo = useMutation({
    mutationFn: (tx: string) => api.soundsUndo(tx),
    onSuccess: () => {
      onMessage(t("sounds.undoneMsg"));
      void qc.invalidateQueries({ queryKey: QK.sounds });
    },
  });
  const cars = view.data?.cars ?? [];
  const sounds = view.data?.sounds ?? [];
  const base = view.data?.baseSounds ?? [];
  const last = view.data?.lastBatch ?? null;
  const changeable = cars.filter((c) => c.changeable && !c.addonBlocked);
  const blocked = cars.filter((c) => c.changeable && c.addonBlocked);
  const fixed = cars.length - changeable.length - blocked.length;
  const all = changeable.length > 0 && changeable.every((c) => picked.has(carKey(c)));
  const working = busy || apply.isPending || undo.isPending;
  const chosen =
    sounds.some((s) => s.name === sound) || base.some((c) => c.models.includes(sound)) ? sound : "";
  const error = apply.error ?? undo.error;
  return (
    <Dialog
      open={open}
      title={t("sounds.bulkTitle")}
      onClose={onClose}
      footer={
        <>
          {last && (
            <Button
              variant="secondary"
              className="h-auto max-w-full whitespace-normal text-left"
              disabled={working}
              data-testid="sounds-undo"
              onClick={() => {
                undo.mutate(last.tx);
              }}
            >
              {last.cars.length === 1 && last.cars[0]
                ? t("sounds.undoOne", { model: last.cars[0].model, sound: last.cars[0].back })
                : t("sounds.undoMany", { count: last.cars.length })}
            </Button>
          )}
          <Button
            disabled={working || chosen === "" || picked.size === 0}
            onClick={() => {
              apply.mutate(
                changeable.filter((c) => picked.has(carKey(c))).map((c) => assignment(c, chosen)),
              );
            }}
          >
            {t("sounds.apply", { count: picked.size })}
          </Button>
        </>
      }
    >
      <div className="space-y-3" data-testid="car-sounds">
        <p className="text-xs text-muted-foreground">{t("sounds.hint")}</p>
        {sounds.length === 0 && base.length === 0 ? (
          <p className="text-xs" data-testid="no-sounds">
            {t("sounds.none")}
          </p>
        ) : (
          <label className="flex min-w-0 flex-col gap-1">
            <span>{t("sounds.pick")}</span>
            <select
              className="w-full min-w-0 truncate rounded border bg-background px-2 py-1 text-xs"
              value={chosen}
              disabled={working}
              data-testid="sound-select"
              onChange={(e) => {
                setSound(e.target.value);
              }}
            >
              <option value="">{t("sounds.pickNone")}</option>
              <SoundOptions addons={sounds} base={base} />
            </select>
            <ArchiveLine name={sounds.find((s) => s.name === chosen)?.modName} />
          </label>
        )}
        <label className="flex items-center gap-2 border-b pb-1 font-medium">
          <input
            type="checkbox"
            checked={all}
            disabled={working || changeable.length === 0}
            data-testid="sounds-all"
            onChange={() => {
              setPicked(all ? new Set() : new Set(changeable.map(carKey)));
            }}
          />
          {t("sounds.all")}
        </label>
        <ul className="max-h-72 space-y-1 overflow-y-auto">
          {changeable.map((c) => (
            <li key={carKey(c)} data-testid="sound-car">
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={picked.has(carKey(c))}
                  disabled={working}
                  onChange={() => {
                    setPicked((prev) => {
                      const next = new Set(prev);
                      if (next.has(carKey(c))) next.delete(carKey(c));
                      else next.add(carKey(c));
                      return next;
                    });
                  }}
                />
                <span className="font-mono text-xs">{c.model}</span>
                <span className="ml-auto font-mono text-xs text-muted-foreground">{c.sound}</span>
              </label>
            </li>
          ))}
          {blocked.map((c) => (
            <li key={carKey(c)} data-testid="sound-car-blocked" className="opacity-60">
              <label className="flex items-center gap-2">
                <input type="checkbox" checked={false} disabled />
                <span className="font-mono text-xs">{c.model}</span>
                <span className="ml-auto font-mono text-xs text-muted-foreground">{c.sound}</span>
              </label>
              <p className="pl-6 text-xs text-muted-foreground">{t("sounds.blocked")}</p>
            </li>
          ))}
        </ul>
        {last && last.cars.length > 1 && (
          <p className="text-xs text-muted-foreground" data-testid="sounds-undo-list">
            {last.cars
              .map((c) => t("sounds.undoCar", { model: c.model, sound: c.back }))
              .join(" · ")}
          </p>
        )}
        {fixed > 0 && (
          <p className="text-xs text-muted-foreground" data-testid="sounds-fixed-count">
            {t("sounds.fixedCount", { count: fixed })}
          </p>
        )}
        {(apply.isPending || undo.isPending) && (
          <p className="text-xs text-muted-foreground" role="status">
            {t("sounds.working")}
          </p>
        )}
        {error && (
          <p role="alert" className="text-xs text-destructive">
            {errorText(error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
