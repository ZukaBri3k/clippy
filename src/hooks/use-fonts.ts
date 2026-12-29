import { useCallback, useEffect, useState } from "react";

import { importFont, listFonts, type FontChoice } from "@/lib/engine";
import { chooseFont } from "@/lib/dialogs";
import { describeProjectError, type ErrorText } from "@/lib/project-texts";

/** The fonts that every project can use. */
export function useFonts(setError: (error: ErrorText | null) => void) {
  const [fonts, setFonts] = useState<FontChoice[]>([]);

  const refresh = useCallback(
    () =>
      listFonts().then(setFonts, (reason) =>
        setError(describeProjectError(reason)),
      ),
    [setError],
  );
  useEffect(() => void refresh(), [refresh]);

  /** Adds a file chosen by the user. Returns its identifier, or `null` without a new font. */
  const add = useCallback(async () => {
    try {
      const path = await chooseFont();
      if (!path) return null;
      setError(null);
      const { id } = await importFont(path);
      await refresh();
      return id;
    } catch (reason) {
      setError(describeProjectError(reason));
      return null;
    }
  }, [refresh, setError]);

  return { fonts, add };
}

export type Fonts = ReturnType<typeof useFonts>;
