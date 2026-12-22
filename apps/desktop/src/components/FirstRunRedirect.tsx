import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { useNavigate } from "react-router";
import { api, QK } from "@/lib/api";

/**
 * On startup: without a game, or when a required dependency is missing (and
 * the user has not dismissed the prompt), open the first-run guide once.
 */
export function FirstRunRedirect() {
  const navigate = useNavigate();
  const done = useRef(false);
  const firstRun = useQuery({ queryKey: QK.firstRun, queryFn: api.firstRunCheck, retry: false });

  useEffect(() => {
    if (done.current || !firstRun.data) return;
    done.current = true;
    if (firstRun.data.showDependencies || !firstRun.data.hasGame) void navigate("/setup");
  }, [firstRun.data, navigate]);

  return null;
}
