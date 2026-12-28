import { useEffect, useState } from "react";

import { checkProject, type Project, type ProjectCheck } from "@/lib/engine";

/** What prevents the clips of the open project from being generated. It is checked again
 * after each change, when a generation ends, and when the user comes back to the window: the
 * file may have been moved in the Finder. `null` until the first answer. */
export function useProjectCheck(
  project: Project | null,
  generating: boolean,
): ProjectCheck | null {
  const [checked, setChecked] = useState<{
    projectId: string;
    check: ProjectCheck;
  } | null>(null);

  useEffect(() => {
    if (!project) return;
    let last = 0;
    const refresh = () => {
      const request = ++last;
      checkProject(project.id).then(
        (check) => {
          if (request === last) setChecked({ projectId: project.id, check });
        },
        // The engine checks again before each generation, and then explains the problem.
        () => {},
      );
    };
    refresh();
    window.addEventListener("focus", refresh);
    return () => {
      last = -1;
      window.removeEventListener("focus", refresh);
    };
  }, [project, generating]);

  return checked && checked.projectId === project?.id ? checked.check : null;
}
