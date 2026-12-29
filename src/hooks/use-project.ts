import { useCallback, useEffect, useRef, useState } from "react";

import {
  cancelImport,
  createProject,
  createProjectFromUrl,
  deleteProject,
  lastProject,
  openProject,
  renameProject,
  replaceSource,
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
  "noTranscriptEntry",
] as const;

const isRefusal = (error: ProjectError): error is Refusal =>
  refusalKinds.some((kind) => kind === error?.kind);

type Activity = "creating" | "opening" | "replacing";

/** Why nothing else can be opened, for example when a video is dropped meanwhile. */
const busyTexts: Record<Activity, ErrorText> = {
  creating: {
    title: "Une vidéo est déjà en cours d'import",
    text: "Attendez la fin de cet import avant d'en choisir une autre.",
  },
  opening: {
    title: "Un projet est en cours d'ouverture",
    text: "Attendez qu'il soit ouvert, puis réessayez.",
  },
  replacing: {
    title: "La vidéo du projet est en cours d'analyse",
    text: "Attendez la fin de cette analyse, puis réessayez.",
  },
};

/** `refusal` is `null` when the change failed for another reason, shown above. */
export type ChangeResult =
  { saved: true } | { saved: false; refusal: Refusal | null };

/** The open project, restored when the application starts. */
export function useProject() {
  const [project, setProject] = useState<Project | null>(null);
  const [error, setError] = useState<ErrorText | null>(null);
  const [activity, setActivity] = useState<"restoring" | Activity | null>(
    "restoring",
  );
  /** Progress of the import from an address, `null` when there is none. */
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const running = useRef<Activity | null>(null);
  /** Settles when the last requested change is over. */
  const lastChange = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    lastProject()
      .then(setProject, (reason) => setError(describeProjectError(reason)))
      .finally(() => setActivity(null));
  }, []);

  /** Runs an operation on the open project once the previous ones are over. */
  const enqueue = useCallback(<Result,>(operation: () => Promise<Result>) => {
    const response = lastChange.current.then(operation);
    lastChange.current = response.catch(() => {});
    return response;
  }, []);

  /** Applies a change that returns the updated project. Changes run one after the other,
   * so that the last response received is always the most recent project. */
  const change = useCallback(
    async (operation: () => Promise<Project>): Promise<ChangeResult> => {
      setError(null);
      try {
        const updated = await enqueue(operation);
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
    [enqueue],
  );

  /** Opens the project that `operation` returns. Returns whether it was opened. */
  const open = useCallback(
    async (
      operation: () => Promise<Project>,
      kind: Activity = "creating",
    ): Promise<boolean> => {
      // A video can be dropped while another one is being read.
      if (running.current) {
        setError(busyTexts[running.current]);
        return false;
      }
      running.current = kind;
      setActivity(kind);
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
        running.current = null;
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

  /** Gives another file to the open project, which keeps its clips. */
  const replace = (projectId: string, path: string) =>
    open(() => enqueue(() => replaceSource(projectId, path)), "replacing");

  /** Opens a project of the list. Returns whether it was opened. */
  const openExisting = (id: string) =>
    // The changes requested on the current project come first.
    open(() => enqueue(() => openProject(id)), "opening");

  /** Renames a project of the list. Rejects with a `ProjectError`. */
  const rename = async (id: string, title: string) => {
    const renamed = await enqueue(() => renameProject(id, title));
    setProject((current) => (current?.id === id ? renamed : current));
  };

  /** Deletes a project of the list. Rejects with a `ProjectError`. */
  const remove = async (id: string) => {
    await enqueue(() => deleteProject(id));
    setProject((current) => (current?.id === id ? null : current));
  };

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
    rename,
    remove,
    replace,
    cancel,
    change,
    setError,
  };
}
