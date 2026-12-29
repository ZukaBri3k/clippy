import type { ReactNode } from "react";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Crop,
  Gamepad2,
  Rows2,
  Sparkles,
  TriangleAlert,
  User,
  X,
  type LucideIcon,
} from "lucide-react";

import { PositionSlider } from "@/components/framing";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { Correction } from "@/hooks/use-correction";
import { useExportedImage, type Shown } from "@/hooks/use-exported-image";
import type { Gaming } from "@/hooks/use-gaming";
import type { CorrectedView } from "@/lib/engine";
import {
  findFramings,
  framingLayouts,
  framingOf,
  visibleFaces,
} from "@/lib/framing";
import { formatPosition } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

/** In seconds. The analysis alone does not show a shorter passage. */
const SHORTEST = 1;

type Kind = CorrectedView["kind"];

/** Opens next to the player, to choose what the passage on screen shows. Each change is saved at
 * once. */
export function PassageEditor({
  correction,
  gaming,
  onClose,
  ...shown
}: Shown & { correction: Correction; gaming: Gaming; onClose: () => void }) {
  const { passage, picking, hasPeople, zone } = correction;
  const { playable } = shown.player;
  const framings = findFramings(shown.preview);
  const number = framingOf(framings, correction.current);
  const framing = framings[number];
  const visible = useExportedImage(
    shown,
    (image, preview) => visibleFaces(preview, image).length,
  );

  const goTo = (other: number) => {
    correction.stopPicking();
    correction.select(framings[other].index);
  };
  const header = (
    <CardHeader>
      <CardTitle>
        {framing ? `Plan ${number + 1} sur ${framings.length}` : "Plan"}
      </CardTitle>
      {framing && (
        <CardDescription className="tabular-nums">
          {formatPosition(framing.start)} à {formatPosition(framing.end)}
        </CardDescription>
      )}
      <CardAction className="flex">
        <Button
          variant="ghost"
          size="icon-sm"
          title="Plan précédent"
          aria-label="Plan précédent"
          disabled={number <= 0}
          onClick={() => goTo(number - 1)}
        >
          <ChevronLeft />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          title="Plan suivant"
          aria-label="Plan suivant"
          disabled={!framing || number + 1 >= framings.length}
          onClick={() => goTo(number + 1)}
        >
          <ChevronRight />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          title="Fermer"
          aria-label="Fermer les réglages du plan"
          onClick={onClose}
        >
          <X />
        </Button>
      </CardAction>
    </CardHeader>
  );
  if (!passage || !framing) {
    return (
      <Card>
        {header}
        <CardContent className="text-sm text-muted-foreground">
          Cliquez sur un repère, sous le lecteur, pour régler ce plan.
        </CardContent>
      </Card>
    );
  }

  const made = passage.correction?.shown.kind ?? "automatic";
  // The person is not known yet, but this is what is being chosen.
  const chosen: Kind = picking ? "person" : made;
  const longer =
    made === "automatic" &&
    passage.correction !== null &&
    framing.end - framing.start >= SHORTEST;

  return (
    <Card>
      {header}
      <CardContent className="flex flex-col gap-2">
        <p id="passage-choices" className="text-sm font-medium">
          Que montrer dans ce plan ?
        </p>
        <div
          role="group"
          aria-labelledby="passage-choices"
          className="flex flex-col gap-1.5"
        >
          <Choice
            icon={Sparkles}
            name="Automatique"
            help={
              made === "automatic"
                ? `Choisi pour vous : ${framingLayouts[passage.layout].toLowerCase()}`
                : "L'application choisit pour vous"
            }
            selected={chosen === "automatic"}
            onSelect={() => {
              if (made === "automatic") correction.stopPicking();
              else void correction.reset(framing.start);
            }}
          >
            {longer && (
              <Button
                variant="outline"
                size="sm"
                className="self-start"
                onClick={() => void correction.cancel()}
              >
                Rétablir la durée d'origine
              </Button>
            )}
          </Choice>
          <Choice
            icon={Gamepad2}
            name="Cam et jeu"
            help="La cam en haut, le jeu en bas"
            selected={chosen === "gaming"}
            onSelect={() => void correction.choose({ kind: "gaming" })}
          />
          <Choice
            icon={User}
            name="Une personne"
            help={
              hasPeople
                ? "Le cadre suit son visage"
                : playable
                  ? "Aucun visage repéré dans ce plan"
                  : "Demande de pouvoir lire la vidéo"
            }
            disabled={!hasPeople && chosen !== "person"}
            selected={chosen === "person"}
            onSelect={correction.pick}
          >
            {picking ? (
              <>
                <p className="text-sm">
                  {visible
                    ? "Cliquez sur la personne dans le lecteur."
                    : "Personne n'est repéré sur cette image. Avancez ou reculez dans le plan."}
                </p>
                <Button
                  variant="outline"
                  size="sm"
                  className="self-start"
                  onClick={correction.stopPicking}
                >
                  Annuler
                </Button>
              </>
            ) : (
              hasPeople && (
                <Button
                  variant="outline"
                  size="sm"
                  className="self-start"
                  onClick={correction.pick}
                >
                  Changer de personne
                </Button>
              )
            )}
          </Choice>
          <Choice
            icon={Rows2}
            name="Deux personnes"
            help={
              passage.canSplit
                ? "L'une au-dessus de l'autre"
                : "Il faut deux visages assez éloignés"
            }
            disabled={!passage.canSplit && chosen !== "split"}
            selected={chosen === "split"}
            onSelect={() => void correction.choose({ kind: "split" })}
          />
          <Choice
            icon={Crop}
            name="Cadre fixe"
            help="Vous choisissez la position"
            selected={chosen === "position"}
            onSelect={() => void correction.fixPosition()}
          >
            {zone && (
              <>
                <PositionSlider
                  key={zone.key}
                  id="correction-position"
                  describedBy="correction-help"
                  value={zone}
                />
                <p
                  id="correction-help"
                  className="text-xs text-muted-foreground"
                >
                  {playable
                    ? "Ou faites glisser le cadre dans le lecteur."
                    : "De gauche à droite."}
                </p>
              </>
            )}
          </Choice>
        </div>
        {passage.correction && !passage.corrected && !picking && (
          <p className="flex gap-2 text-sm">
            <TriangleAlert className="size-4 shrink-0 translate-y-0.5" />
            Ce choix n'est pas possible dans ce plan, qui reste en automatique.
          </p>
        )}
        {passage.layout === "gaming" && !picking && (
          <div className="flex flex-col gap-2 border-t pt-3">
            <p className="text-sm font-medium">Zones cam et jeu</p>
            <p className="text-sm text-muted-foreground">
              {playable &&
                "Faites glisser les cadres dans le lecteur, ou leur coin pour les agrandir. "}
              Elles servent à tous les plans cam et jeu du clip.
            </p>
            {gaming.hasChosenZones && (
              <Button
                variant="outline"
                size="sm"
                className="self-start"
                onClick={() => void gaming.resetZones()}
              >
                Zones automatiques
              </Button>
            )}
          </div>
        )}
      </CardContent>
    </Card>
  );
}

/** Something that a passage can show. `children` are its settings, once it is selected. */
function Choice({
  icon: Icon,
  name,
  help,
  selected,
  disabled = false,
  onSelect,
  children,
}: {
  icon: LucideIcon;
  name: string;
  help: string;
  selected: boolean;
  disabled?: boolean;
  onSelect: () => void;
  children?: ReactNode;
}) {
  return (
    <div
      className={cn(
        "rounded-lg border",
        selected ? "border-primary bg-muted" : "hover:bg-muted/50",
        disabled && "opacity-50 hover:bg-transparent",
      )}
    >
      <button
        type="button"
        aria-pressed={selected}
        disabled={disabled}
        className="flex w-full cursor-pointer items-center gap-3 rounded-lg px-3 py-2 text-left outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-not-allowed"
        onClick={() => {
          if (!selected) onSelect();
        }}
      >
        <Icon className="size-5 shrink-0" />
        <span className="min-w-0 flex-1">
          <span className="block text-sm font-medium">{name}</span>
          <span className="block text-xs text-muted-foreground">{help}</span>
        </span>
        {selected && <Check className="size-4 shrink-0" />}
      </button>
      {selected && children && (
        <div className="flex flex-col gap-2 px-3 pb-3">{children}</div>
      )}
    </div>
  );
}
