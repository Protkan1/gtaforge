import { useQuery } from "@tanstack/react-query";

import { api, QK } from "@/lib/api";

/** A115: the add-on cars with their sounds (one query for the Garage). */
export function useCarSounds() {
  return useQuery({ queryKey: QK.sounds, queryFn: api.soundsList });
}
