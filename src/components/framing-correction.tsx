import type { Correction } from "@/hooks/use-correction";
import { useExportedImage, type Shown } from "@/hooks/use-exported-image";
import { visibleFaces } from "@/lib/framing";

/** What is added around a face to make it easier to click, in fraction of its size. */
const MARGIN = 0.25;

/** Shows the people who can be chosen over the image, which it must cover exactly. */
export function PersonPicker({
  correction,
  ...shown
}: Shown & { correction: Correction }) {
  const { clip, preview } = shown;
  const image = useExportedImage(shown, (image) => image);
  if (image === null) return null;
  const people = visibleFaces(preview, image);
  const percent = (fraction: number) => `${fraction * 100}%`;
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      {people.map(([left, top, width, height], index) => (
        <button
          key={index}
          type="button"
          className="pointer-events-auto absolute cursor-pointer rounded-lg border-3 border-emerald-400 bg-emerald-400/20 outline-none hover:bg-emerald-400/50 focus-visible:ring-3 focus-visible:ring-white"
          style={{
            left: percent(left - width * MARGIN),
            top: percent(top - height * MARGIN),
            width: percent(width * (1 + 2 * MARGIN)),
            height: percent(height * (1 + 2 * MARGIN)),
          }}
          title="Montrer cette personne"
          aria-label={`Montrer la personne ${index + 1} sur ${people.length}, de gauche à droite`}
          onClick={() =>
            void correction.choose({
              kind: "person",
              time: clip.start + image / preview.frameRate,
              x: left + width / 2,
              y: top + height / 2,
            })
          }
        />
      ))}
    </div>
  );
}
