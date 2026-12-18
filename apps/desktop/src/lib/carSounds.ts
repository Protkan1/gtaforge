import { useQuery } from "@tanstack/react-query";

import { api, QK } from "@/lib/api";

/** A115: the add-on cars with their sounds (one query for the Garage). */
export function useCarSounds() {
  return useQuery({ queryKey: QK.sounds, queryFn: api.soundsList });
}

/** A short, readable name for a sound pack from its archive name:
 * "be5c3b-Lamborghini 5.2L V10 Engine Sound by Aquaphobic v3.0.rar" →
 * "Lamborghini V10". Falls back to the sound name. Display only. */
export function soundTitle(soundName: string, modName: string): string {
  const short = modName
    .replace(/\.(rar|zip|7z|oiv)$/i, "")
    .replace(/^[0-9a-f]{6,}-/i, "")
    .replace(/\s+by\s+.*$/i, "")
    .replace(/\s+v?\d+(\.\d+)+\s*$/i, "")
    .replace(/\s+engine\s+sound.*$/i, "")
    .replace(/\s+\d+(\.\d+)?\s*L\b/gi, "")
    .replace(/[_\s]+/g, " ")
    .trim();
  return short === "" || short.toLowerCase() === soundName.toLowerCase()
    ? soundName
    : `${short} (${soundName})`;
}
