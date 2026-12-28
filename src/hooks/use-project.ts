import { useCallback, useEffect, useRef, useState } from "react";

import {
  createProject,
  lastProject,
  type ClipFieldError,
  type Project,
  type ProjectError,
} from "@/lib/engine";
import { describeProjectError, type ErrorText } from "@/lib/project-texts";

/** `fieldErrors` is empty when the change failed for another reason, shown above. */
export type ChangeResult =
  | { saved: true }
  | { saved: false; fieldErrors: ClipFieldError[] };

/** The open project, restored when the application starts. */
export function useProject() {
  const [project, setProject] = useState<Project | null>(null);
  const [error, setError] = useState<ErrorText | null>(null);
  const [activity, setActivity] = useState<"restoring" | "creating" | null>(
    "restoring",
  );
  const creating = useRef(false);
  /** Settles when the last requested change is over. */
  const lastChange = useRef<Promise<unknown>>(Promise.resolve());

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

  /** Applies a change that returns the updated project. Changes run one after the other,
   * so that the last response received is always the most recent project. */
  const change = useCallback(
    async (operation: () => Promise<Project>): Promise<ChangeResult> => {
      setError(null);
      try {
        const response = lastChange.current.then(operation);
        lastChange.current = response.catch(() => {});
        const updated = await response;
        // Another project may have been created in the meantime.
        setProject((current) =>
          current?.id === updated.id ? updated : current,
        );
        return { saved: true };
      } catch (reason) {
        const error = reason as ProjectError;
        if (error?.kind === "invalidClip") {
          return { saved: false, fieldErrors: error.errors };
        }
        setError(describeProjectError(reason));
        return { saved: false, fieldErrors: [] };
      }
    },
    [],
  );

  return { project, error, activity, create, change, setError };
}
