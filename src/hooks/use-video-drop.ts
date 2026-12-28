import { useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";

/** Calls `onDrop` with the files dropped anywhere in the window. */
export function useVideoDrop(onDrop: (paths: string[]) => void) {
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    const listening = getCurrentWebview().onDragDropEvent(({ payload }) => {
      setDragging(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop" && payload.paths.length > 0) {
        onDrop(payload.paths);
      }
    });
    return () => void listening.then((stop) => stop());
  }, [onDrop]);

  return dragging;
}
