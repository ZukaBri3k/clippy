import { useCallback, useEffect, useRef, useState } from "react";

import {
  cancelImport,
  createProject,
  createProjectFromUrl,
  lastProject,
  openProject,
  type ImportProgress,
  type Project,
  type ProjectError,
} from "@/lib/engine";
import { describeProjectError, type ErrorText } from "@/lib/project-texts";

/** What the user entered is refused, and can be corrected where it was entered. */
export type Refusal = Extract<
  ProjectError,
  { kind: (typeof refusalKinds)[number] }
>;

const refusalKinds = [
  "invalidClip",
  "malformedImport",
  "invalidImport",
] as const;

const isRefusal = (error: ProjectError): error is Refusal =>
  refusalKinds.some((kind) => kind === error?.kind);

/** `refusal` is `null` when the change failed for another reason, shown above. */
export type ChangeResult =
  { saved: true } | { saved: false; refusal: Refusal | null };

/** The open project, restored when the application starts. */
export function useProject() {
  const [project, setProject] = useState<Project | null>(null);
  const [error, setError] = useState<ErrorText | null>(null);
  const [activity, setActivity] = useState<"restoring" | "creating" | "opening" | null>(
    "restoring",
  );
  /** Progress of the import from an address, `null` when there is none. */
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const busy = useRef(false);
  /** Settles when the last requested change is over. */
  const lastChange = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    lastProject()
      .then(setProject, (reason) => setError(describeProjectError(reason)))
      .finally(() => setActivity(null));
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
        if (isRefusal(error)) return { saved: false, refusal: error };
        setError(describeProjectError(reason));
        return { saved: false, refusal: null };
      }
    },
    [],
  );

  /** Opens the project that `operation` returns. Returns whether it was opened. */
  const open = useCallback(
    async (
      operation: () => Promise<Project>,
      activity: "creating" | "opening" = "creating",
    ): Promise<boolean> => {
      // A video can be dropped while another one is being read.
      if (busy.current) {
        setError({
          title: "Une vidéo est déjà en cours d'import",
          text: "Attendez la fin de cet import avant d'en choisir une autre.",
        });
        return false;
      }
      busy.current = true;
      setActivity(activity);
      setError(null);
      let opened: Project | null = null;
      try {
        opened = await operation();
        setProject(opened);
        setError(null);
      } catch (reason) {
        // The user knows about it: this is what they asked for.
        if ((reason as ProjectError)?.kind !== "importCancelled") {
          setError(describeProjectError(reason));
        }
      } finally {
        busy.current = false;
        setActivity(null);
      }
      return opened !== null;
    },
    [],
  );

  const create = useCallback(
    (path: string) => open(() => createProject(path)),
    [open],
  );

  /** Opens a project of the list. Returns whether it was opened. */
  const openExisting = (id: string) =>
    // The changes requested on the current project come first.
    open(() => lastChange.current.then(() => openProject(id)), "opening");

  /** Creates a project from the address of a video. Returns whether it was created. */
  const createFromUrl = (address: string) =>
    open(async () => {
      let settled = false;
      // Shown from the start: the server can take a while to answer.
      setProgress({ step: "downloading", received: 0, total: null });
      try {
        return await createProjectFromUrl(address, (progress) => {
          // The last messages can arrive after the response.
          if (!settled) setProgress(progress);
        });
      } finally {
        settled = true;
        setProgress(null);
      }
    });

  const cancel = useCallback(() => {
    cancelImport().catch((reason) => setError(describeProjectError(reason)));
  }, []);

  return {
    project,
    error,
    activity,
    progress,
    create,
    createFromUrl,
    openExisting,
    cancel,
    change,
    setError,
  };
}
