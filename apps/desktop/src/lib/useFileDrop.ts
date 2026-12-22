import { useEffect, useRef, useState } from "react";
import { inTauri } from "@/lib/api";

/** Files dropped on the window (Tauri gives real paths); ignored while
 * `busy`. */
export function useFileDrop(onDrop: (paths: string[]) => void, busy: boolean) {
  const [dragging, setDragging] = useState(false);
  const [drops, setDrops] = useState(0);
  const busyRef = useRef(busy);
  const dropRef = useRef(onDrop);
  useEffect(() => {
    busyRef.current = busy;
    dropRef.current = onDrop;
  });
  useEffect(() => {
    if (!inTauri()) return;
    // The listener is registered asynchronously: if the page is gone (or
    // React re-runs the effect) before it is ready, remove it at once, or
    // every drop would start one analysis per leaked listener.
    let un: (() => void) | undefined;
    let gone = false;
    void import("@tauri-apps/api/webview").then(({ getCurrentWebview }) =>
      getCurrentWebview()
        .onDragDropEvent((ev) => {
          if (ev.payload.type === "over" || ev.payload.type === "enter") setDragging(true);
          else if (ev.payload.type === "leave") setDragging(false);
          else {
            setDragging(false);
            if (ev.payload.paths.length > 0 && !busyRef.current) {
              setDrops((n) => n + 1);
              dropRef.current(ev.payload.paths);
            }
          }
        })
        .then((f) => {
          if (gone) f();
          else un = f;
        }),
    );
    return () => {
      gone = true;
      un?.();
    };
  }, []);
  return { dragging, drops };
}
