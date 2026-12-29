import { useEffect, useRef } from "react";

import type { useProject } from "@/hooks/use-project";
import type { Project } from "@/lib/engine";

/** Changes a part of some settings. The other parts are the last ones requested, even when
 * they are not saved yet. */
export function useSettings<Settings>(
  settings: Settings,
  change: ReturnType<typeof useProject>["change"],
  save: (settings: Settings) => Promise<Project>,
) {
  const latest = useRef(settings);
  const saved = useRef(settings);
  const pending = useRef(0);
  useEffect(() => {
    saved.current = settings;
    if (pending.current === 0) latest.current = settings;
  }, [settings]);

  return async (changed: Partial<Settings>) => {
    const requested = { ...latest.current, ...changed };
    latest.current = requested;
    pending.current += 1;
    const result = await change(() => save(requested));
    pending.current -= 1;
    if (!result.saved && pending.current === 0) latest.current = saved.current;
  };
}
