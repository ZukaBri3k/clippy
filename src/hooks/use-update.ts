import { useCallback, useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

import type { ErrorText } from "@/lib/project-texts";

export type UpdateState =
  | { step: "unknown" }
  | { step: "checking" }
  | { step: "upToDate" }
  | { step: "available" }
  | { step: "downloading"; received: number; total: number | null }
  | { step: "installing" }
  /** Installed, but the application did not restart by itself. */
  | { step: "installed" };

/** The new version of the application, looked for when it starts. `busy` tells that something is
 * in progress that restarting would interrupt. */
export function useUpdate(busy: boolean) {
  const [version, setVersion] = useState<string | null>(null);
  const [state, setState] = useState<UpdateState>({ step: "unknown" });
  const [error, setError] = useState<ErrorText | null>(null);
  const [newVersion, setNewVersion] = useState<string | null>(null);
  const update = useRef<Update | null>(null);
  const busyNow = useRef(busy);
  useEffect(() => {
    busyNow.current = busy;
  }, [busy]);

  /** Without Internet, the application opens as usual: the failure is only shown to a user who
   * asked for the check. */
  const look = useCallback(async (asked: boolean) => {
    setState({ step: "checking" });
    setError(null);
    try {
      update.current = await check({ timeout: 15_000 });
      setNewVersion(update.current?.version ?? null);
      setState({ step: update.current ? "available" : "upToDate" });
    } catch (reason) {
      setState({ step: "unknown" });
      if (asked) {
        setError({
          title: "La recherche de mise à jour a échoué",
          text: `Vérifiez votre connexion, puis réessayez. Détail : ${String(reason)}`,
        });
      }
    }
  }, []);

  useEffect(() => {
    void getVersion().then(setVersion);
    // The version of the source code is often behind the last release.
    if (!import.meta.env.DEV) void look(false);
  }, [look]);

  async function install() {
    const found = update.current;
    if (!found || busy) return;
    setError(null);
    setState({ step: "downloading", received: 0, total: null });
    let received = 0;
    let total: number | null = null;
    try {
      await found.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? null;
        } else if (event.event === "Progress") {
          received += event.data.chunkLength;
          setState({ step: "downloading", received, total });
        } else {
          setState({ step: "installing" });
        }
      });
    } catch (reason) {
      setState({ step: "available" });
      setError({
        title: "La mise à jour a échoué",
        text: `Vérifiez votre connexion, puis réessayez. Détail : ${String(reason)}`,
      });
      return;
    }
    setState({ step: "installed" });
    // Something was started during the download: the user restarts when it is over.
    if (busyNow.current) return;
    try {
      await relaunch();
    } catch {
      // The page then asks to restart by hand.
    }
  }

  return {
    version,
    newVersion,
    state,
    error,
    busy,
    look: () => void look(true),
    install: () => void install(),
  };
}

export type AppUpdate = ReturnType<typeof useUpdate>;
