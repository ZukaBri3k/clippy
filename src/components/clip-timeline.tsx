import { useRef, type KeyboardEvent, type PointerEvent } from "react";

import type { Changes } from "@/hooks/use-changes";
import type { Correction } from "@/hooks/use-correction";
import { usePosition, type Player } from "@/hooks/use-player";
import type { Clip, FramingPassage, FramingPreview } from "@/lib/engine";
import {
  describePassage,
  findFramings,
  framingOf,
  percent,
} from "@/lib/framing";
import { formatPosition } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

/** In screen pixels. A shorter gesture is a click. */
const DRAG_THRESHOLD = 3;

/** How many images a key moves a pin by, alone or with the shift key. */
const KEY_STEP = 1;
const LONG_KEY_STEP = 10;

/** The part of the video that a clip shows, with a pin where each of its passages begins. */
export function ClipTimeline({
  clip,
  preview,
  player,
  correction,
  changes,
  onOpen,
}: {
  clip: Clip;
  /** Without any pin until the clip is analysed. */
  preview: FramingPreview | null;
  player: Player;
  correction: Correction;
  changes: Changes;
  /** Opens the settings of the passage on screen. */
  onOpen: () => void;
}) {
  /** Its width is the duration of the clip. */
  const scale = useRef<HTMLDivElement>(null);
  const place = (time: number) =>
    Math.min(Math.max((time - clip.start) / (clip.end - clip.start), 0), 1);
  const framings = preview ? findFramings(preview) : [];
  const shown = framingOf(framings, correction.current);
  return (
    <div className="flex flex-col gap-2">
      {/* The margins hold half of the first pin and of the last one. */}
      <div className="px-2.5">
        <div ref={scale} className={cn("relative", preview ? "h-12" : "h-5")}>
          {!preview && (
            <div className="absolute inset-x-0 bottom-1.5 h-2 rounded-full bg-muted-foreground/30" />
          )}
          {framings.map(({ index }, number) => {
            const start = place(changes.startOf(index));
            const next = framings[number + 1];
            const end = next ? place(changes.startOf(next.index)) : 1;
            return (
              <div
                key={number}
                className={cn(
                  "absolute bottom-1.5 h-2 rounded-full border-x border-card",
                  number === shown ? "bg-primary/60" : "bg-muted-foreground/30",
                )}
                style={{ left: percent(start), width: percent(end - start) }}
              />
            );
          })}
          {player.playable && <PositionSlider clip={clip} player={player} />}
          {preview &&
            framings.map(({ index, passage }, number) => (
              <Pin
                key={number}
                number={number + 1}
                passage={passage}
                place={place(changes.startOf(index))}
                start={changes.startOf(index)}
                current={number === shown}
                onOpen={() => {
                  correction.select(index);
                  onOpen();
                }}
                onDrag={(pixels, from) => {
                  const width = scale.current?.clientWidth ?? 0;
                  if (width === 0) return;
                  const seconds = (pixels / width) * (clip.end - clip.start);
                  changes.move(index, from + seconds);
                }}
                onDrop={() => void changes.save()}
                onStep={(images) => {
                  changes.move(
                    index,
                    changes.startOf(index) + images / preview.frameRate,
                  );
                  changes.saveSoon();
                }}
              />
            ))}
        </div>
      </div>
      {preview && (
        <p className="text-sm text-muted-foreground">
          Cliquez sur un repère pour régler ce plan.
          {framings.length > 1 &&
            " Faites-le glisser pour que le plan commence plus tôt ou plus tard."}
        </p>
      )}
    </div>
  );
}

function PositionSlider({ clip, player }: { clip: Clip; player: Player }) {
  const position = usePosition(player);
  const { controls } = player;

  function onKeyDown(event: KeyboardEvent) {
    const actions: Record<string, () => void> = {
      ArrowLeft: () => controls.step(-1),
      ArrowRight: () => controls.step(1),
      " ": controls.toggle,
    };
    const action = actions[event.key];
    if (!action) return;
    event.preventDefault();
    action();
  }

  return (
    <input
      type="range"
      aria-label="Position dans le clip"
      aria-valuetext={formatPosition(position)}
      // The thumb is 1 rem wide: its middle is exactly at the position.
      className="absolute -inset-x-2 bottom-0 h-5 w-[calc(100%+1rem)] cursor-pointer appearance-none bg-transparent outline-none [&::-webkit-slider-thumb]:size-4 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:border-2 [&::-webkit-slider-thumb]:border-card [&::-webkit-slider-thumb]:bg-primary [&::-webkit-slider-thumb]:shadow focus-visible:[&::-webkit-slider-thumb]:ring-3 focus-visible:[&::-webkit-slider-thumb]:ring-ring/50"
      min={clip.start}
      max={clip.end}
      step="any"
      value={position}
      onChange={(event) => controls.move(event.target.valueAsNumber)}
      onKeyDown={onKeyDown}
    />
  );
}

/** Where a passage begins. A click opens its settings, and a longer gesture moves it. */
function Pin({
  number,
  passage,
  place,
  start,
  current,
  onOpen,
  onDrag,
  onDrop,
  onStep,
}: {
  /** From 1. */
  number: number;
  passage: FramingPassage;
  /** From 0 to 1 in the clip. */
  place: number;
  /** In seconds from the beginning of the source. */
  start: number;
  current: boolean;
  onOpen: () => void;
  /** `pixels` is the distance since the gesture began, when the pin was at `from`. */
  onDrag: (pixels: number, from: number) => void;
  onDrop: () => void;
  onStep: (images: number) => void;
}) {
  const drag = useRef<{ x: number; from: number; moved: boolean } | null>(null);
  /** The click that ends a gesture does not open the settings. */
  const dragged = useRef(false);
  const movable = passage.startRange !== null;

  function onPointerDown(event: PointerEvent<HTMLButtonElement>) {
    dragged.current = false;
    if (event.button !== 0 || !movable) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, from: start, moved: false };
  }

  function onPointerMove(event: PointerEvent<HTMLButtonElement>) {
    const gesture = drag.current;
    if (!gesture) return;
    const distance = event.clientX - gesture.x;
    if (!gesture.moved && Math.abs(distance) < DRAG_THRESHOLD) return;
    gesture.moved = true;
    dragged.current = true;
    onDrag(distance, gesture.from);
  }

  function onKeyDown(event: KeyboardEvent) {
    const directions: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };
    const direction = directions[event.key];
    if (!direction || !movable) return;
    event.preventDefault();
    onStep(direction * (event.shiftKey ? LONG_KEY_STEP : KEY_STEP));
  }

  const description = `${formatPosition(start)} : ${describePassage(passage)}`;
  return (
    <button
      type="button"
      className={cn(
        "group absolute top-0 flex h-9 w-5 -translate-x-1/2 touch-none flex-col items-center outline-none select-none",
        movable ? "cursor-ew-resize" : "cursor-pointer",
        // The pins may overlap.
        current ? "z-10" : "hover:z-10 focus-visible:z-10",
      )}
      style={{ left: percent(place) }}
      title={description}
      aria-label={
        `Plan ${number}, ${description}` +
        (movable ? ". Flèches pour déplacer son début" : "")
      }
      aria-current={current ? "true" : undefined}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onLostPointerCapture={() => {
        const moved = drag.current?.moved;
        drag.current = null;
        if (moved) onDrop();
      }}
      onClick={() => {
        if (!dragged.current) onOpen();
        dragged.current = false;
      }}
      onKeyDown={onKeyDown}
    >
      <span
        className={cn(
          "flex size-5 shrink-0 items-center justify-center rounded-full border text-[0.65rem] leading-none font-medium tabular-nums group-focus-visible:ring-3 group-focus-visible:ring-ring/50",
          movable
            ? "border-primary bg-primary text-primary-foreground"
            : "border-muted-foreground/50 bg-card text-foreground",
          current && "ring-2 ring-primary ring-offset-2 ring-offset-card",
        )}
      >
        {number}
      </span>
      <span
        className={cn(
          "w-0.5 flex-1",
          movable ? "bg-primary" : "bg-muted-foreground/50",
        )}
      />
    </button>
  );
}
