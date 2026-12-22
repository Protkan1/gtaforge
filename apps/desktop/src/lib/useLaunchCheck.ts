import { useQuery } from "@tanstack/react-query";
import { api, QK } from "@/lib/api";

/**
 * The "Oyun açılmıyor" helper. Asking for its state is also what puts things
 * back after the game closes, so it is asked again while something waits.
 */
export function useLaunchCheck() {
  return useQuery({
    queryKey: QK.launchCheck,
    queryFn: api.launchCheckState,
    refetchInterval: (q) => (q.state.data?.waiting ? 3000 : false),
    refetchIntervalInBackground: true,
    retry: false,
  });
}
