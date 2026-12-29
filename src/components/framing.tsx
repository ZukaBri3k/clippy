import { useRef, type PointerEvent, type ReactNode } from "react";

import { Scissors } from "lucide-react";

import { AnalysisPanel } from "@/components/framing-preview";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import type { Framing } from "@/hooks/use-framing";
import type { Preview } from "@/hooks/use-framing-preview";
import type { FramingMode, Source } from "@/lib/engine";
import { CENTRED, framingModes, keptZone } from "@/lib/framing";
import { cn } from "@/lib/utils";

/** In screen pixels. A shorter gesture is a click. */
const DRAG_THRESHOLD = 3;

/** A position that follows a gesture, and is saved at its end. */
type AdjustedPosition = Pick<
  Framing,
  "position" | "adjustable" | "move" | "save"
>;

/** Shows the zone kept by the export over the image, which it must cover exactly. */
export function FramingZone({
  source,
  framing,
  onClick,
}: {
  source: Source;
  framing: AdjustedPosition;
  onClick: () => void;
}) {
  const drag = useRef<{ x: number; position: number; moved: boolean } | null>(
    null,
  );
  const zone = keptZone(source, framing.position);
  const percent = (fraction: number) => `${fraction * 100}%`;

  function onPointerDown(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = {
      x: event.clientX,
      position: framing.position,
      moved: false,
    };
  }

  function onPointerMove(event: PointerEvent<HTMLDivElement>) {
    const start = drag.current;
    const image = event.currentTarget.parentElement;
    if (!start || !image) return;
    const distance = event.clientX - start.x;
    if (!start.moved && Math.abs(distance) < DRAG_THRESHOLD) return;
    start.moved = true;
    const travel = image.clientWidth * (1 - zone.width);
    framing.move(start.position + distance / travel);
  }

  function onPointerUp() {
    if (drag.current && !drag.current.moved) onClick();
  }

  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      <div
        className={cn(
          // The shadow darkens everything that is left out.
          "absolute border-2 border-white/90 shadow-[0_0_0_9999px_rgb(0_0_0/0.6)]",
          framing.adjustable &&
            "pointer-events-auto cursor-ew-resize touch-none select-none",
        )}
        style={{
          left: percent(zone.left),
          top: percent(zone.top),
          width: percent(zone.width),
          height: percent(zone.height),
        }}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onLostPointerCapture={() => {
          drag.current = null;
          void framing.save();
        }}
      />
    </div>
  );
}

export function FramingControls({
  framing,
  preview,
  editing,
  onEdit,
  hasPreview,
}: {
  framing: Framing;
  preview: Preview;
  /** The passages of the clip are being corrected next to the player. */
  editing: boolean;
  onEdit: () => void;
  /** The zone is shown over the image. */
  hasPreview: boolean;
}) {
  const { clip, mode, wideEnough, adjustable } = framing;
  const automatic = mode === "automatic" && wideEnough;
  return (
    <div className="flex flex-col gap-2 border-t pt-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <fieldset
          className="flex flex-1 flex-wrap items-center gap-x-4 gap-y-2 text-sm"
          disabled={!adjustable}
          aria-describedby="framing-help"
        >
          <legend className="float-left font-medium">Cadrage du clip</legend>
          {(Object.keys(framingModes) as FramingMode[]).map((value) => (
            <label key={value} className="flex items-center gap-2">
              <input
                type="radio"
                name="framing-mode"
                className="accent-primary"
                checked={mode === value}
                onChange={() => void framing.setMode(value)}
              />
              {framingModes[value]}
            </label>
          ))}
        </fieldset>
        <Button
          variant="outline"
          size="sm"
          disabled={!adjustable || framing.isCommonMode}
          title="Chaque clip garde sa position manuelle"
          onClick={() => void framing.applyModeToAll()}
        >
          Ce mode pour tous les clips
        </Button>
      </div>
      <p className="text-sm font-medium break-words">{clip?.title}</p>
      {automatic ? (
        <SplitScreenControl framing={framing} />
      ) : (
        <PositionControls framing={framing} />
      )}
      <p id="framing-help" className="text-sm text-muted-foreground">
        {!wideEnough
          ? "Cette image n'est pas plus large que le format 9:16 : toute sa largeur est conservée."
          : !clip
            ? "Ajoutez un clip pour régler son cadrage."
            : automatic
              ? preview.result
                ? hasPreview
                  ? "Le lecteur montre ce que gardera l'export, à l'arrêt comme en lecture, tant qu'il est dans ce clip."
                  : "Ce cadrage sera celui de l'export."
                : "Le cadrage sera calculé à la génération : la zone montrera la personne qui parle. Un plan sans visage utilisera la position du mode manuel. Analysez le clip pour voir le résultat avant."
              : hasPreview
                ? "La zone claire est conservée dans ce clip. Faites-la glisser pour recentrer le sujet, ou cliquez sur un autre clip pour régler le sien."
                : "Position de la zone conservée dans ce clip, de gauche à droite. Cliquez sur un autre clip pour régler le sien."}
      </p>
      {automatic &&
        clip &&
        !editing &&
        (preview.result ? (
          <Button
            variant="outline"
            size="sm"
            className="self-start"
            onClick={onEdit}
          >
            <Scissors />
            Éditer les passages
          </Button>
        ) : (
          <AnalysisPanel preview={preview} />
        ))}
    </div>
  );
}

/** The option of an automatic framing. */
function SplitScreenControl({ framing }: { framing: Framing }) {
  return (
    <div className="flex items-start gap-2">
      <input
        id="split-screen"
        type="checkbox"
        className="mt-0.5 size-4 shrink-0 accent-primary"
        checked={framing.splitScreen}
        disabled={!framing.adjustable}
        aria-describedby="split-screen-help"
        onChange={(event) => void framing.setSplitScreen(event.target.checked)}
      />
      <div className="flex flex-col gap-1">
        <Label htmlFor="split-screen">
          Écran partagé quand deux personnes sont à l'image
        </Label>
        <p id="split-screen-help" className="text-sm text-muted-foreground">
          L'une au-dessus de l'autre, celle de gauche en haut. Le reste du clip
          est en plein écran.
        </p>
      </div>
    </div>
  );
}

/** The place of the zone in a manual framing. */
function PositionControls({ framing }: { framing: Framing }) {
  return (
    <PositionSlider id="framing" describedBy="framing-help" value={framing}>
      <Button
        variant="outline"
        size="sm"
        disabled={!framing.adjustable || framing.isCommonPosition}
        title="Tous les clips passent en manuel, à cette position"
        onClick={() => void framing.applyPositionToAll()}
      >
        Cette position pour tous
      </Button>
    </PositionSlider>
  );
}

/** `children` are other buttons. */
export function PositionSlider({
  id,
  describedBy,
  value: { position, adjustable, move, save },
  children,
}: {
  id: string;
  /** The identifier of the text that explains it. */
  describedBy: string;
  value: AdjustedPosition;
  children?: ReactNode;
}) {
  const percentage = Math.round(position * 100);
  return (
    <div className="flex flex-wrap items-center gap-3">
      <Label htmlFor={id} className="shrink-0">
        Position
      </Label>
      <input
        id={id}
        type="range"
        aria-describedby={describedBy}
        aria-valuetext={`${percentage} % depuis la gauche`}
        className="min-w-24 flex-1 accent-primary"
        min={0}
        max={1}
        step={0.01}
        value={adjustable ? position : CENTRED}
        disabled={!adjustable}
        onChange={(event) => move(event.target.valueAsNumber)}
        onPointerUp={() => void save()}
        onKeyUp={() => void save()}
        onBlur={() => void save()}
      />
      <Button
        variant="outline"
        size="sm"
        disabled={!adjustable || position === CENTRED}
        onClick={() => {
          move(CENTRED);
          void save();
        }}
      >
        Recentrer
      </Button>
      {children}
    </div>
  );
}
