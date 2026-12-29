import { useRef, type KeyboardEvent, type PointerEvent } from "react";

import { PreviewZones, Shade } from "@/components/framing-preview";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { useExportedImage, type Shown } from "@/hooks/use-exported-image";
import type { Gaming, GamingPart } from "@/hooks/use-gaming";
import type { Rectangle } from "@/lib/engine";
import { findPassage, shownZones, zoneStyle } from "@/lib/framing";
import { cn } from "@/lib/utils";

/** In screen pixels. A shorter gesture is a click. */
const DRAG_THRESHOLD = 3;
/** The least height of a zone, in fraction of the image. */
const SMALLEST = 0.05;
/** What a key moves, in fraction of the image. */
const KEY_STEP = 0.01;

/** In the order of the zones of a passage. */
const parts: {
  part: GamingPart;
  name: string;
  border: string;
  fill: string;
}[] = [
  {
    part: "webcam",
    name: "Cam",
    border: "border-sky-400",
    fill: "bg-sky-400",
  },
  {
    part: "game",
    name: "Jeu",
    border: "border-amber-400",
    fill: "bg-amber-400",
  },
];

/** The option of an automatic framing. */
export function GamingControl({
  gaming,
  canDrag,
}: {
  gaming: Gaming;
  /** The zones are shown over the image. */
  canDrag: boolean;
}) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex min-h-7 flex-wrap items-center gap-2">
        <input
          id="gaming"
          type="checkbox"
          className="size-4 shrink-0 accent-primary"
          aria-describedby="gaming-help"
          checked={gaming.enabled}
          disabled={!gaming.available}
          onChange={(event) => void gaming.setEnabled(event.target.checked)}
        />
        <Label htmlFor="gaming">Mode gaming : la cam en haut, le jeu en bas</Label>
        {gaming.enabled && gaming.hasChosenZones && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => void gaming.resetZones()}
          >
            Zones automatiques
          </Button>
        )}
      </div>
      <p id="gaming-help" className="text-sm text-muted-foreground">
        {!gaming.enabled
          ? !gaming.refused &&
            "Se coche tout seul quand l'analyse repère une webcam."
          : (gaming.found ? "Webcam repérée. " : "") +
            (canDrag
              ? "Faites glisser les cadres Cam et Jeu, ou leur coin pour les agrandir."
              : "")}
      </p>
    </div>
  );
}

/** Shows what the export keeps of the image on screen, which it must cover exactly. The zones of
 * a game can be moved. */
export function GamingZones({ gaming, ...shown }: Shown & { gaming: Gaming }) {
  const { preview, player } = shown;
  const image = useExportedImage(shown, (image) => image);
  const found = image === null ? null : findPassage(preview, image);
  const passage = found && preview.passages[found.index];
  if (image === null || !found || passage?.layout !== "gaming") {
    return <PreviewZones {...shown} />;
  }
  const zones = shownZones(passage, found.offset).map(
    ([left, top, width, height], index): Rectangle => {
      const draft = gaming.draftOf(parts[index].part);
      return draft
        ? [draft.left, draft.top, (draft.height * width) / height, draft.height]
        : [left, top, width, height];
    },
  );
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      <Shade zones={zones} />
      {/* The webcam comes last: it stays within reach when the zones overlap. */}
      {[1, 0].map((index) => (
        <GamingZoneBox
          key={index}
          {...parts[index]}
          zone={zones[index]}
          onStart={() => {
            // The zone belongs to this image.
            if (player.playing) player.controls.goTo(player.controls.position());
          }}
          onMove={([left, top, , height]) =>
            gaming.move(parts[index].part, {
              left,
              top,
              height,
              around: index === 0 ? preview.webcams[image] : null,
            })
          }
          onEnd={() => void gaming.save()}
          onClick={player.controls.toggle}
        />
      ))}
    </div>
  );
}

/** Moves the zone, which stays in the image and keeps its format. */
function moved([left, top, width, height]: Rectangle, x: number, y: number) {
  const within = (place: number, size: number) =>
    Math.min(Math.max(place, 0), 1 - size);
  return [
    within(left + x, width),
    within(top + y, height),
    width,
    height,
  ] satisfies Rectangle;
}

/** Moves the bottom right corner of the zone, the other one stays where it is. */
function resized([left, top, width, height]: Rectangle, x: number, y: number) {
  const format = width / height;
  const wanted = Math.max(height + y, (width + x) / format);
  const largest = Math.min(1 - top, (1 - left) / format);
  const chosen = Math.min(Math.max(wanted, SMALLEST), largest);
  return [left, top, chosen * format, chosen] satisfies Rectangle;
}

function GamingZoneBox({
  name,
  border,
  fill,
  zone,
  onStart,
  onMove,
  onEnd,
  onClick,
}: {
  name: string;
  border: string;
  fill: string;
  zone: Rectangle;
  onStart: () => void;
  onMove: (zone: Rectangle) => void;
  onEnd: () => void;
  onClick: () => void;
}) {
  const drag = useRef<{
    x: number;
    y: number;
    zone: Rectangle;
    change: typeof moved;
    moved: boolean;
  } | null>(null);

  const start =
    (change: typeof moved) => (event: PointerEvent<HTMLDivElement>) => {
      if (event.button !== 0) return;
      event.stopPropagation();
      event.currentTarget.setPointerCapture(event.pointerId);
      drag.current = {
        x: event.clientX,
        y: event.clientY,
        zone,
        change,
        moved: false,
      };
    };

  function follow(event: PointerEvent<HTMLDivElement>) {
    const from = drag.current;
    const image = event.currentTarget.closest("[data-zone]")?.parentElement;
    if (!from || !image) return;
    event.stopPropagation();
    const [x, y] = [event.clientX - from.x, event.clientY - from.y];
    if (!from.moved) {
      if (Math.hypot(x, y) < DRAG_THRESHOLD) return;
      from.moved = true;
      onStart();
    }
    onMove(
      from.change(from.zone, x / image.clientWidth, y / image.clientHeight),
    );
  }

  function release(event: PointerEvent<HTMLDivElement>) {
    event.stopPropagation();
    if (drag.current && !drag.current.moved) onClick();
  }

  function stop(event: PointerEvent<HTMLDivElement>) {
    event.stopPropagation();
    drag.current = null;
    onEnd();
  }

  const gesture = (change: typeof moved) => ({
    onPointerDown: start(change),
    onPointerMove: follow,
    onPointerUp: release,
    onLostPointerCapture: stop,
  });

  function onKeyDown(event: KeyboardEvent) {
    const steps: Record<string, [number, number]> = {
      ArrowLeft: [-KEY_STEP, 0],
      ArrowRight: [KEY_STEP, 0],
      ArrowUp: [0, -KEY_STEP],
      ArrowDown: [0, KEY_STEP],
    };
    const step = steps[event.key];
    if (!step) return;
    event.preventDefault();
    onStart();
    if (event.shiftKey) {
      // A single direction is enough: the format does not change.
      const size = step[0] + step[1];
      onMove(resized(zone, size < 0 ? -1 : 0, size));
    } else {
      onMove(moved(zone, ...step));
    }
  }

  return (
    <div
      data-zone
      role="group"
      tabIndex={0}
      aria-label={`Zone ${name}. Flèches pour la déplacer, Maj et flèches pour l'agrandir`}
      className={cn(
        "pointer-events-auto absolute cursor-move touch-none border-2 outline-none select-none focus-visible:ring-3 focus-visible:ring-white",
        border,
      )}
      style={zoneStyle(zone)}
      {...gesture(moved)}
      onKeyDown={onKeyDown}
      onKeyUp={onEnd}
    >
      <span
        className={cn(
          "absolute top-1 left-1 rounded px-1.5 text-xs font-medium text-black",
          fill,
        )}
      >
        {name}
      </span>
      <div
        className={cn(
          "absolute right-0 bottom-0 size-3 cursor-nwse-resize touch-none rounded-tl",
          fill,
        )}
        {...gesture(resized)}
      />
    </div>
  );
}
