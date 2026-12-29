import { Columns2, Move, ScanFace, Undo2, X } from "lucide-react";

import { PositionSlider } from "@/components/framing";
import { Button } from "@/components/ui/button";
import type { Correction } from "@/hooks/use-correction";
import { useExportedImage, type Shown } from "@/hooks/use-exported-image";
import { visibleFaces } from "@/lib/framing";
import { formatPosition } from "@/lib/project-texts";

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

/** Changes what the passage on screen shows. */
export function CorrectionPanel({
  correction,
  ...shown
}: Shown & { correction: Correction }) {
  const { passage, picking, hasPeople, zone } = correction;
  const { playable } = shown.player;
  const visible = useExportedImage(
    shown,
    (image, preview) => visibleFaces(preview, image).length,
  );
  if (!passage) {
    return (
      <p className="text-sm text-muted-foreground">
        Cliquez sur un passage pour le voir et le corriger.
      </p>
    );
  }
  const kind = passage.correction?.shown.kind;
  return (
    <div className="flex flex-col gap-2">
      <p className="text-sm font-medium">
        Corriger le passage de{" "}
        <span className="tabular-nums">
          {formatPosition(passage.start)} à {formatPosition(passage.end)}
        </span>
      </p>
      <div className="flex flex-wrap gap-2">
        <Button
          variant={kind === "person" ? "secondary" : "outline"}
          size="sm"
          aria-pressed={kind === "person"}
          disabled={!hasPeople}
          onClick={picking ? correction.stopPicking : correction.pick}
        >
          {picking ? <X /> : <ScanFace />}
          {picking ? "Ne plus choisir" : "Choisir une personne"}
        </Button>
        <Button
          variant={kind === "split" ? "secondary" : "outline"}
          size="sm"
          aria-pressed={kind === "split"}
          // Nothing to correct when the analysis already shows it.
          disabled={
            kind !== "split" &&
            (!passage.canSplit || passage.layout === "split")
          }
          onClick={() => {
            if (kind !== "split") void correction.choose({ kind: "split" });
          }}
        >
          <Columns2 className="rotate-90" />
          Écran partagé
        </Button>
        <Button
          variant={kind === "position" ? "secondary" : "outline"}
          size="sm"
          aria-pressed={kind === "position"}
          onClick={() => {
            if (kind !== "position") void correction.fixPosition();
          }}
        >
          <Move />
          Position fixe
        </Button>
        {passage.correction && (
          <Button
            variant="ghost"
            size="sm"
            title="Revenir au cadrage automatique de ce passage"
            onClick={() => void correction.cancel()}
          >
            <Undo2 />
            Annuler la correction
          </Button>
        )}
      </div>
      {zone && (
        <PositionSlider
          key={zone.key}
          id="correction-position"
          describedBy="correction-help"
          value={zone}
        />
      )}
      <p id="correction-help" className="text-sm text-muted-foreground">
        {describeChoices(correction, playable, visible !== null && visible > 0)}
      </p>
    </div>
  );
}

/** Explains what the user can do now. */
function describeChoices(
  { passage, picking, hasPeople, zone }: Correction,
  playable: boolean,
  /** Someone can be chosen in the image on screen. */
  isSomeoneVisible: boolean,
) {
  if (picking) {
    return isSomeoneVisible
      ? "Cliquez dans le lecteur sur la personne à montrer."
      : "Personne n'est repéré sur cette image. Avancez ou reculez dans le passage.";
  }
  if (zone) {
    return playable
      ? "Faites glisser la zone dans le lecteur, ou utilisez le curseur."
      : "Position de la zone, de gauche à droite.";
  }
  if (!playable) {
    return "Choisir une personne demande de voir la vidéo, qui ne peut pas être lue ici.";
  }
  if (!hasPeople) return "Aucun visage n'est repéré dans ce passage.";
  if (!passage?.canSplit) {
    return "L'écran partagé demande deux personnes assez éloignées l'une de l'autre.";
  }
  return "Le reste du clip ne change pas.";
}
