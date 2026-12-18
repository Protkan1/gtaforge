import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { api, QK, type CarSound, type SoundAssignment } from "@/lib/api";
import { useErrorText } from "@/lib/useErrorText";

const carKey = (c: CarSound) => `${c.modId}#${String(c.partIndex)}#${c.model}`;

const assignment = (c: CarSound, sound: string | null): SoundAssignment => ({
  modId: c.modId,
  partIndex: c.partIndex,
  model: c.model,
  sound,
});

/** A115: "put this sound on that car". The Garage's add-on cars with the
 * sound each uses; ticked cars get the chosen sound in one step, which can
 * be undone in one step; each car can go back to its own sound alone. */
export function CarSounds({
  busy,
  onMessage,
}: {
  busy: boolean;
  onMessage: (text: string) => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const errorText = useErrorText();
  const view = useQuery({ queryKey: QK.sounds, queryFn: api.soundsList });
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [sound, setSound] = useState("");
  const done = (text: string) => {
    onMessage(text);
    setPicked(new Set());
    void qc.invalidateQueries({ queryKey: QK.sounds });
  };
  const apply = useMutation({
    mutationFn: (list: SoundAssignment[]) => api.soundsSet(list),
    onSuccess: (_tx, list) => {
      done(
        list.length === 1 && list[0]?.sound === null
          ? t("sounds.backMsg", { name: list[0].model })
          : t("sounds.appliedMsg", { count: list.length, sound }),
      );
    },
  });
  const undo = useMutation({
    mutationFn: (tx: string) => api.soundsUndo(tx),
    onSuccess: () => {
      done(t("sounds.undoneMsg"));
    },
  });
  const cars = view.data?.cars ?? [];
  if (cars.length === 0) return null;
  const sounds = view.data?.sounds ?? [];
  const last = view.data?.lastBatch ?? null;
  const changeable = cars.filter((c) => c.changeable);
  const all = changeable.length > 0 && changeable.every((c) => picked.has(carKey(c)));
  const working = busy || apply.isPending || undo.isPending;
  const chosen = sounds.some((s) => s.name === sound) ? sound : "";
  const toggle = (c: CarSound) => {
    setPicked((prev) => {
      const next = new Set(prev);
      if (next.has(carKey(c))) next.delete(carKey(c));
      else next.add(carKey(c));
      return next;
    });
  };
  const error = apply.error ?? undo.error;
  return (
    <details className="mb-4 rounded-md border p-3 text-sm" data-testid="car-sounds">
      <summary className="cursor-pointer font-medium">
        {t("sounds.title", { count: cars.length })}
      </summary>
      <p className="mt-1 text-xs text-muted-foreground">{t("sounds.hint")}</p>
      {sounds.length === 0 ? (
        <p className="mt-2 text-xs" data-testid="no-sounds">
          {t("sounds.none")}
        </p>
      ) : (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-2">
            <span>{t("sounds.pick")}</span>
            <select
              className="rounded border bg-background px-2 py-1 font-mono text-xs"
              value={chosen}
              disabled={working}
              data-testid="sound-select"
              onChange={(e) => {
                setSound(e.target.value);
              }}
            >
              <option value="">{t("sounds.pickNone")}</option>
              {sounds.map((s) => (
                <option key={s.name} value={s.name}>
                  {s.name} — {s.modName}
                </option>
              ))}
            </select>
          </label>
          <Button
            size="sm"
            disabled={working || chosen === "" || picked.size === 0}
            onClick={() => {
              apply.mutate(
                changeable.filter((c) => picked.has(carKey(c))).map((c) => assignment(c, chosen)),
              );
            }}
          >
            {t("sounds.apply", { count: picked.size })}
          </Button>
        </div>
      )}
      {last && (
        <Button
          className="mt-2"
          size="sm"
          variant="secondary"
          disabled={working}
          data-testid="sounds-undo"
          onClick={() => {
            undo.mutate(last[0]);
          }}
        >
          {t("sounds.undo", { count: last[1] })}
        </Button>
      )}
      {(apply.isPending || undo.isPending) && (
        <p className="mt-2 text-xs text-muted-foreground" role="status">
          {t("sounds.working")}
        </p>
      )}
      {error && (
        <p role="alert" className="mt-2 text-xs text-destructive">
          {errorText(error)}
        </p>
      )}
      <label className="mt-3 flex items-center gap-2 border-b pb-1 font-medium">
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
      <ul className="mt-1 space-y-1">
        {cars.map((c) => (
          <li key={carKey(c)} className="flex flex-wrap items-center gap-2" data-testid="sound-car">
            <label className="flex flex-1 items-center gap-2">
              <input
                type="checkbox"
                checked={picked.has(carKey(c))}
                disabled={working || !c.changeable}
                onChange={() => {
                  toggle(c);
                }}
              />
              <span className="font-mono text-xs">{c.model}</span>
              <span className="text-xs text-muted-foreground">{c.modName}</span>
            </label>
            <span className="text-xs" data-testid="car-sound">
              {t("sounds.current")} <span className="font-mono">{c.sound}</span>
              {c.sound === c.original ? (
                <span className="text-muted-foreground"> ({t("sounds.own")})</span>
              ) : (
                <span className="text-muted-foreground">
                  {" "}
                  ({t("sounds.originalWas", { sound: c.original })})
                </span>
              )}
            </span>
            {c.soundMissing && (
              <span className="w-full text-xs text-warning">{t("sounds.missing")}</span>
            )}
            {!c.changeable && (
              <span className="w-full text-xs text-muted-foreground">{t("sounds.fixed")}</span>
            )}
            {c.changeable && c.sound !== c.original && (
              <Button
                size="sm"
                variant="ghost"
                disabled={working}
                data-testid="sound-back"
                onClick={() => {
                  apply.mutate([assignment(c, null)]);
                }}
              >
                {t("sounds.back")}
              </Button>
            )}
          </li>
        ))}
      </ul>
    </details>
  );
}
