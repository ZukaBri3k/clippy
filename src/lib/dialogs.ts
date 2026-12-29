import { open } from "@tauri-apps/plugin-dialog";

/** Returns `null` when the user cancels. */
export const chooseFont = () =>
  open({
    title: "Importer une police",
    multiple: false,
    directory: false,
    filters: [{ name: "Polices", extensions: ["ttf", "otf"] }],
  });

/** Returns `null` when the user cancels. */
export const chooseVideo = (title: string) =>
  open({
    title,
    multiple: false,
    directory: false,
    filters: [
      { name: "Vidéos", extensions: ["mp4", "m4v", "mov", "mkv", "webm"] },
    ],
  });
