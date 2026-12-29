import type { KeyboardEvent } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  Pause,
  Play,
  StepBack,
  StepForward,
  TriangleAlert,
} from "lucide-react";

import { FramingControls, FramingZone } from "@/components/framing";
import { PersonPicker } from "@/components/framing-correction";
import { GamingZones } from "@/components/gaming";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import type { Correction } from "@/hooks/use-correction";
import type { Framing } from "@/hooks/use-framing";
import type { Preview } from "@/hooks/use-framing-preview";
import type { Gaming } from "@/hooks/use-gaming";
import { usePosition, type Player } from "@/hooks/use-player";
import type { Source } from "@/lib/engine";
import { formatDuration, formatPosition } from "@/lib/project-texts";

export function PlayerCard({
  source,
  found,
  player,
  framing,
  preview,
  correction,
  gaming,
  editing,
  onEdit,
}: {
  source: Source;
  found: boolean;
  player: Player;
  framing: Framing;
  preview: Preview;
  correction: Correction;
  gaming: Gaming;
  /** The passages of the clip are being corrected next to the player. */
  editing: boolean;
  onEdit: () => void;
}) {
  const shown = framing.clip &&
    preview.result && {
      source,
      clip: framing.clip,
      preview: preview.result,
      player,
    };
  const ratio = source.width / source.height;
  return (
    <Card>
      <CardHeader>
        <CardTitle className="break-words">
          {framing.clip?.title ?? "Lecteur"}
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        {!found ? (
          <p className="text-muted-foreground">
            La lecture reprendra quand la vidéo sera retrouvée.
          </p>
        ) : player.status === "unplayable" ? (
          <Alert>
            <TriangleAlert />
            <AlertTitle>Cette vidéo ne peut pas être lue ici</AlertTitle>
            <AlertDescription>
              Le lecteur de macOS ne sait pas décoder son format. Vous pouvez
              toujours saisir le début et la fin des clips à la main.
            </AlertDescription>
          </Alert>
        ) : (
          <>
            <div className="overflow-hidden rounded-lg bg-black">
              {/* Has exactly the size of the image, for the zone to be at its place. */}
              <div
                className="relative mx-auto"
                style={{ aspectRatio: ratio, maxWidth: `${50 * ratio}vh` }}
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
            <PlayerControls source={source} player={player} />
          </>
        )}
        <FramingControls
          framing={framing}
          preview={preview}
          gaming={gaming}
          editing={editing}
          onEdit={onEdit}
          hasPreview={found && player.status !== "unplayable"}
        />
      </CardContent>
    </Card>
  );
}

function PlayerControls({
  source,
  player,
}: {
  source: Source;
  player: Player;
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
      <input
        type="range"
        aria-label="Position dans la vidéo"
        aria-valuetext={formatPosition(position)}
        className="w-full accent-primary"
        min={0}
        max={source.duration}
        step="any"
        value={position}
        disabled={disabled}
        onChange={(event) => controls.move(event.target.valueAsNumber)}
        onKeyDown={onSliderKey}
      />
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
            / {formatDuration(source.duration)}
          </span>
        </span>
      </div>
    </>
  );
}
