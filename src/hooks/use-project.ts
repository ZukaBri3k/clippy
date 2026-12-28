import { useCallback, useEffect, useRef, useState } from "react";

import {
  cancelImport,
  createProject,
  createProjectFromUrl,
  lastProject,
  setReference,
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
  const [activity, setActivity] = useState<"restoring" | "creating" | null>(
    "restoring",
  );
  /** Progress of the import from an address, `null` when there is none. */
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  /** A YouTube link waiting for the video file it refers to. */
  const [pendingReference, setPendingReference] = useState<string | null>(null);
  const creating = useRef(false);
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

  /** Gives the waiting reference to a project. */
  const attachReference = useCallback(
    async (projectId: string) => {
      if (pendingReference === null) return;
      const link = pendingReference;
      const result = await change(() => setReference(projectId, link));
      if (result.saved) setPendingReference(null);
    },
    [pendingReference, change],
  );

  /** Opens the project that `operation` creates, and gives it the waiting reference.
   * Returns whether a project was created. */
  const open = useCallback(
    async (operation: () => Promise<Project>): Promise<boolean> => {
      // A video can be dropped while another one is being read.
      if (creating.current) {
        setError({
          title: "Une vidéo est déjà en cours d'import",
          text: "Attendez la fin de cet import avant d'en choisir une autre.",
        });
        return false;
      }
      creating.current = true;
      setActivity("creating");
      setError(null);
      let created: Project | null = null;
      try {
        created = await operation();
        setProject(created);
        setError(null);
        await attachReference(created.id);
      } catch (reason) {
        // The user knows about it: this is what they asked for.
        if ((reason as ProjectError)?.kind !== "importCancelled") {
          setError(describeProjectError(reason));
        }
      } finally {
        creating.current = false;
        setActivity(null);
      }
      return created !== null;
    },
    [attachReference],
  );

  const create = useCallback(
    (path: string) => open(() => createProject(path)),
    [open],
  );

  /** Creates a project from the address of a video, or keeps a YouTube link until its file
   * is given. Returns whether the address has been used, and can be cleared. */
  const createFromUrl = async (address: string): Promise<boolean> => {
    let isYoutubeLink = false;
    let settled = false;
    const created = await open(async () => {
      // Shown from the start: the server can take a while to answer.
      setProgress({ step: "downloading", received: 0, total: null });
      try {
        return await createProjectFromUrl(address, (progress) => {
          // The last messages can arrive after the response.
          if (!settled) setProgress(progress);
        });
      } catch (reason) {
        isYoutubeLink = (reason as ProjectError)?.kind === "youtubeLink";
        throw reason;
      } finally {
        settled = true;
        setProgress(null);
      }
    });
    if (isYoutubeLink) {
      // Explained next to the request for the file, and not as an error.
      setError(null);
      setPendingReference(address.trim());
    }
    return created || isYoutubeLink;
  };

  const cancel = useCallback(() => {
    cancelImport().catch((reason) => setError(describeProjectError(reason)));
  }, []);

  return {
    project,
    error,
    activity,
    progress,
    pendingReference,
    create,
    createFromUrl,
    cancel,
    attachReference,
    forgetReference: () => setPendingReference(null),
    change,
    setError,
  };
}
