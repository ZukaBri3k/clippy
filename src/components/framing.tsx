import { useRef, type PointerEvent } from "react";

import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import type { Framing } from "@/hooks/use-framing";
import type { Source } from "@/lib/engine";
import { CENTRED, keptZone } from "@/lib/framing";
import { cn } from "@/lib/utils";

/** In screen pixels. A shorter gesture is a click. */
const DRAG_THRESHOLD = 3;

/** Shows the zone kept by the export over the image, which it must cover exactly. */
export function FramingZone({
  source,
  framing,
  onClick,
}: {
  source: Source;
  framing: Framing;
  onClick: () => void;
}) {
  const drag = useRef<{ x: number; framing: number; moved: boolean } | null>(
    null,
  );
  const zone = keptZone(source, framing.value);
  const percent = (fraction: number) => `${fraction * 100}%`;

  function onPointerDown(event: PointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, framing: framing.value, moved: false };
  }

  function onPointerMove(event: PointerEvent<HTMLDivElement>) {
    const start = drag.current;
    const image = event.currentTarget.parentElement;
    if (!start || !image) return;
    const distance = event.clientX - start.x;
    if (!start.moved && Math.abs(distance) < DRAG_THRESHOLD) return;
    start.moved = true;
    const travel = image.clientWidth * (1 - zone.width);
    framing.move(start.framing + distance / travel);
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
  hasPreview,
}: {
  framing: Framing;
  /** The zone is shown over the image. */
  hasPreview: boolean;
}) {
  const { value, adjustable, move, save } = framing;
  const percentage = Math.round(value * 100);
  return (
    <div className="flex flex-col gap-1 border-t pt-3">
      <div className="flex items-center gap-3">
        <Label htmlFor="framing">Cadrage</Label>
        <input
          id="framing"
          type="range"
          aria-describedby="framing-help"
          aria-valuetext={`${percentage} % depuis la gauche`}
          className="min-w-0 flex-1 accent-primary"
          min={0}
          max={1}
          step={0.01}
          value={adjustable ? value : CENTRED}
          disabled={!adjustable}
          onChange={(event) => move(event.target.valueAsNumber)}
          onPointerUp={() => void save()}
          onKeyUp={() => void save()}
          onBlur={() => void save()}
        />
        <Button
          variant="outline"
          size="sm"
          disabled={!adjustable || value === CENTRED}
          onClick={() => {
            move(CENTRED);
            void save();
          }}
        >
          Recentrer
        </Button>
      </div>
      <p id="framing-help" className="text-sm text-muted-foreground">
        {!adjustable
          ? "Cette image n'est pas plus large que le format 9:16 : toute sa largeur est conservée."
          : hasPreview
            ? "La zone claire est conservée dans tous les clips du projet. Faites-la glisser pour recentrer le sujet."
            : "Position de la zone conservée dans tous les clips du projet, de gauche à droite."}
      </p>
    </div>
  );
}
