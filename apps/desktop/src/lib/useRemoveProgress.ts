import { useEffect, useState } from "react";
import { api, type RemoveProgress } from "@/lib/api";

/** Live removal progress while `active` (events from the backend). */
export function useRemoveProgress(active: boolean): RemoveProgress | null {
  const [p, setP] = useState<RemoveProgress | null>(null);
  const [wasActive, setWasActive] = useState(active);
  if (active !== wasActive) {
    // A new run starts with no progress (reset during render, not in an effect).
    setWasActive(active);
    if (active) setP(null);
  }
  useEffect(() => {
    if (!active) return;
    let gone = false;
    const un = api.onRemoveProgress((ev) => {
      if (!gone) setP(ev);
    });
    return () => {
      gone = true;
      void un.then((f) => {
        f();
      });
    };
  }, [active]);
  return p;
}
