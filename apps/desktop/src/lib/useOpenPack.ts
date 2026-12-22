import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api, QK } from "@/lib/api";
import { useInstallSession } from "@/store/installSession";

export const isPack = (path: string) => path.toLowerCase().endsWith(".gfpack");

/** M7a: opens a `.gfpack`; the Install page shows it. */
export function useOpenPack(onOpened?: () => void) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (path: string) => api.packOpen(path),
    onSuccess: (p) => {
      // The finish screen of an earlier install does not belong to it.
      useInstallSession.setState({ pack: p, packPaths: [], done: null });
      onOpened?.();
    },
    onSettled: () => {
      void qc.invalidateQueries({ queryKey: QK.packs });
    },
  });
}
