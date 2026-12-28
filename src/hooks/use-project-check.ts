import { useCallback, useEffect, useRef, useState } from "react";

import { checkProject, type Project, type ProjectCheck } from "@/lib/engine";

/** Until the first answer. The engine checks again before each generation anyway. */
const nothingWrong: ProjectCheck = { sourceFound: true, invalidClips: [] };

/** What prevents the clips of the open project from being generated. It is checked again
 * after each change, when a generation ends, and when the user comes back to the window: the
 * file may have been moved in the Finder. */
export function useProjectCheck(project: Project | null, generating: boolean) {
  const [checked, setChecked] = useState<{
    projectId: string;
    check: ProjectCheck;
  } | null>(null);
  const lastRequest = useRef(0);
  const projectId = project?.id;

  const refresh = useCallback(() => {
    const request = ++lastRequest.current;
    if (projectId === undefined) return;
    checkProject(projectId).then(
      (check) => {
        if (request === lastRequest.current) setChecked({ projectId, check });
      },
      () => {},
    );
  }, [projectId]);

  useEffect(refresh, [refresh, project, generating]);

  useEffect(() => {
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [refresh]);

  const check = checked?.projectId === projectId ? checked?.check : undefined;
  return { check: check ?? nothingWrong, refresh };
}
