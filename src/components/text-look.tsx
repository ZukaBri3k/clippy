import { useEffect, useRef, useState } from "react";

import type { Fonts } from "@/hooks/use-fonts";

export const selectStyle =
  "h-7 rounded-lg border bg-background px-2 text-sm dark:bg-input/30";

const importValue = "import";

/** The fonts of the application, those imported by the user, and a way to add one. */
export function FontSelect({
  label,
  value,
  fonts: { fonts, add },
  onChange,
}: {
  label: string;
  value: string;
  fonts: Fonts;
  onChange: (id: string) => void;
}) {
  const imported = fonts.filter((font) => font.imported);
  const included = fonts.filter((font) => !font.imported);
  const missing = fonts.length > 0 && !fonts.some(({ id }) => id === value);

  async function choose(id: string) {
    const chosen = id === importValue ? await add() : id;
    if (chosen) onChange(chosen);
  }

  return (
    <select
      className={`${selectStyle} max-w-48`}
      aria-label={label}
      title={label}
      value={value}
      onChange={(event) => void choose(event.target.value)}
    >
      {missing && (
        <option value={value} disabled>
          Police introuvable
        </option>
      )}
      <optgroup label="Par défaut">
        {included.map(({ id, name }) => (
          <option key={id} value={id}>
            {name}
          </option>
        ))}
      </optgroup>
      {imported.length > 0 && (
        <optgroup label="Mes polices">
          {imported.map(({ id, name }) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </optgroup>
      )}
      <hr />
      <option value={importValue}>Importer une police…</option>
    </select>
  );
}

/** How long the colour must stay the same to be saved, in milliseconds. */
const SETTLED = 300;

export function ColorPicker({
  label,
  value,
  onChange,
}: {
  label: string;
  /** Written `#rrggbb`. */
  value: string;
  /** Called once the user stops moving in the palette. */
  onChange: (color: string) => void;
}) {
  /** The colour that is not saved yet. */
  const [moving, setMoving] = useState<string | null>(null);
  const save = useRef(onChange);
  const unsaved = useRef<string | null>(null);
  useEffect(() => {
    save.current = onChange;
  });

  function flush() {
    if (unsaved.current !== null) save.current(unsaved.current);
    unsaved.current = null;
  }

  useEffect(() => {
    if (moving === null) return;
    const timer = setTimeout(flush, SETTLED);
    return () => clearTimeout(timer);
  }, [moving]);
  useEffect(() => setMoving(null), [value]);
  // The page can be left before the colour is saved.
  useEffect(() => flush, []);

  return (
    <input
      type="color"
      className="h-7 w-10 shrink-0 cursor-pointer rounded-lg border bg-background p-0.5 dark:bg-input/30"
      aria-label={label}
      title={label}
      value={moving ?? value}
      onChange={(event) => {
        unsaved.current = event.target.value;
        setMoving(event.target.value);
      }}
    />
  );
}
