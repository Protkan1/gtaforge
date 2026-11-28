import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { useNavigate } from "react-router";
import { api, QK } from "@/lib/api";

/**
 * On startup: if a required dependency is missing (and the user has not
 * dismissed the prompt), open Doctor → Dependencies once.
 */
export function FirstRunRedirect() {
  const navigate = useNavigate();
  const done = useRef(false);
  const firstRun = useQuery({ queryKey: QK.firstRun, queryFn: api.firstRunCheck, retry: false });

  useEffect(() => {
    if (done.current || !firstRun.data) return;
    done.current = true;
    if (firstRun.data.showDependencies) {
      void navigate("/doctor?tab=deps");
    } else if (!firstRun.data.hasGame) {
      void navigate("/doctor");
    }
  }, [firstRun.data, navigate]);

  return null;
}
