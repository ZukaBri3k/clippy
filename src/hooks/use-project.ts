import { useCallback, useEffect, useRef, useState } from "react";

import { createProject, lastProject, type Project } from "@/lib/engine";
import { describeProjectError, type ErrorText } from "@/lib/project-texts";

/** The open project, restored when the application starts. */
export function useProject() {
  const [project, setProject] = useState<Project | null>(null);
  const [error, setError] = useState<ErrorText | null>(null);
  const [activity, setActivity] = useState<"restoring" | "creating" | null>(
    "restoring",
  );
  const creating = useRef(false);

  useEffect(() => {
    lastProject()
      .then(setProject, (reason) => setError(describeProjectError(reason)))
      .finally(() => setActivity(null));
  }, []);

  const create = useCallback(async (path: string) => {
    // A video can be dropped while another one is being read.
    if (creating.current) return;
    creating.current = true;
    setActivity("creating");
    setError(null);
    try {
      setProject(await createProject(path));
    } catch (reason) {
      setError(describeProjectError(reason));
    } finally {
      creating.current = false;
      setActivity(null);
    }
  }, []);

  return { project, error, activity, create, setError };
}
