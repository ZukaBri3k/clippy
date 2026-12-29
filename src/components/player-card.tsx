import type { KeyboardEvent, ReactNode } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  Check,
  Pause,
  Play,
  StepBack,
  StepForward,
  TriangleAlert,
} from "lucide-react";

import { ClipTimeline } from "@/components/clip-timeline";
import { FramingControls, FramingZone } from "@/components/framing";
import { PersonPicker } from "@/components/framing-correction";
import { AnalysisPanel } from "@/components/framing-preview";
import { GamingZones } from "@/components/gaming";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { Changes } from "@/hooks/use-changes";
import type { Correction } from "@/hooks/use-correction";
import type { Framing } from "@/hooks/use-framing";
import type { Preview } from "@/hooks/use-framing-preview";
import type { Gaming } from "@/hooks/use-gaming";
import { usePosition, type Player } from "@/hooks/use-player";
import { clipPlayer } from "@/lib/clip-player";
import type { Source } from "@/lib/engine";
import { formatDuration, formatPosition } from "@/lib/project-texts";

export function PlayerCard({
  source,
  found,
  player: wholePlayer,
  framing,
  preview,
  correction,
  changes,
  gaming,
  editing,
  onEdit,
  onOpenPassage,
  onFinish,
}: {
  source: Source;
  found: boolean;
  player: Player;
  framing: Framing;
  preview: Preview;
  correction: Correction;
  changes: Changes;
  gaming: Gaming;
  /** The passages of the clip are being corrected: the player only shows the clip. */
  editing: boolean;
  onEdit: () => void;
  /** Opens the settings of the passage on screen. */
  onOpenPassage: () => void;
  onFinish: () => void;
}) {
  const edited = editing ? framing.clip : null;
  const player = edited ? clipPlayer(wholePlayer, edited) : wholePlayer;
  const shown = framing.clip &&
    preview.result && {
      source,
      clip: framing.clip,
      preview: preview.result,
      player,
    };
  const ratio = source.width / source.height;
  const timeline = edited && (
    <ClipTimeline
      clip={edited}
      preview={preview.result ?? null}
      player={player}
      correction={correction}
      changes={changes}
      onOpen={onOpenPassage}
    />
  );
  return (
    <Card>
      <CardHeader>
        <CardTitle className="break-words">
          {framing.clip?.title ?? "Lecteur"}
        </CardTitle>
        {editing && (
          <CardAction>
            <Button
              size="sm"
              title="Revenir à la liste des clips"
              onClick={onFinish}
            >
              <Check />
              Terminer
            </Button>
          </CardAction>
        )}
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        {!found ? (
          <>
            <p className="text-muted-foreground">
              La lecture reprendra quand la vidéo sera retrouvée.
            </p>
            {timeline}
          </>
        ) : player.status === "unplayable" ? (
          <>
            <Alert>
              <TriangleAlert />
              <AlertTitle>Cette vidéo ne peut pas être lue ici</AlertTitle>
              <AlertDescription>
                Le lecteur de macOS ne sait pas décoder son format. Vous pouvez
                toujours saisir le début et la fin des clips à la main.
              </AlertDescription>
            </Alert>
            {timeline}
          </>
        ) : (
          <>
            <div className="overflow-hidden rounded-lg bg-black">
              {/* Has exactly the size of the image, for the zone to be at its place. */}
              <div
                className="relative mx-auto"
                style={{
                  aspectRatio: ratio,
                  // The timeline stays in view below.
                  maxWidth: `${(editing ? 62 : 50) * ratio}vh`,
                }}
              >
                <video
                  key={player.key}
                  ref={player.ref}
                  src={convertFileSrc(source.path)}
                  preload="auto"
                  playsInline
                  className="size-full"
                  onClick={player.controls.toggle}
                  {...player.events}
                />
                {player.playable && framing.mode === "manual" && (
                  <FramingZone
                    source={source}
                    framing={framing}
                    onClick={player.controls.toggle}
                  />
                )}
                {player.playable &&
                  shown &&
                  (correction.zone ? (
                    <FramingZone
                      key={correction.zone.key}
                      source={source}
                      framing={correction.zone}
                      onClick={player.controls.toggle}
                    />
                  ) : (
                    <GamingZones {...shown} gaming={gaming} />
                  ))}
                {player.playable && shown && correction.picking && (
                  <PersonPicker {...shown} correction={correction} />
                )}
              </div>
            </div>
            <PlayerControls
              player={player}
              timeline={timeline}
              end={edited?.end ?? source.duration}
            />
          </>
        )}
        {!editing ? (
          <FramingControls
            framing={framing}
            preview={preview}
            gaming={gaming}
            onEdit={onEdit}
            hasPreview={found && player.status !== "unplayable"}
          />
        ) : (
          // The framing is chosen for each passage, next to the player.
          !preview.result && <AnalysisPanel preview={preview} />
        )}
      </CardContent>
    </Card>
  );
}

function PlayerControls({
  player,
  timeline,
  end,
}: {
  player: Player;
  /** Takes the place of the slider of the whole video. */
  timeline: ReactNode;
  /** What can be played, in seconds. */
  end: number;
}) {
  const position = usePosition(player);
  const { controls, playing } = player;
  const disabled = !player.playable;

  function onSliderKey(event: KeyboardEvent) {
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
    <>
      {timeline || (
        <input
          type="range"
          aria-label="Position dans la vidéo"
          aria-valuetext={formatPosition(position)}
          className="w-full accent-primary"
          min={0}
          max={end}
          step="any"
          value={position}
          disabled={disabled}
          onChange={(event) => controls.move(event.target.valueAsNumber)}
          onKeyDown={onSliderKey}
        />
      )}
      <div className="flex flex-wrap items-center gap-2">
        <Button
          size="icon"
          disabled={disabled}
          aria-label={playing ? "Pause" : "Lecture"}
          title={playing ? "Pause" : "Lecture"}
          onClick={controls.toggle}
        >
          {playing ? <Pause /> : <Play />}
        </Button>
        <Button
          variant="outline"
          size="icon"
          disabled={disabled}
          aria-label="Image précédente"
          title="Image précédente"
          onClick={() => controls.step(-1)}
        >
          <StepBack />
        </Button>
        <Button
          variant="outline"
          size="icon"
          disabled={disabled}
          aria-label="Image suivante"
          title="Image suivante"
          onClick={() => controls.step(1)}
        >
          <StepForward />
        </Button>
        <span className="ml-auto text-right tabular-nums">
          <span className="font-medium">{formatPosition(position)}</span>
          <span className="text-muted-foreground">
            {" "}
            / {timeline ? formatPosition(end) : formatDuration(end)}
          </span>
        </span>
      </div>
    </>
  );
}
