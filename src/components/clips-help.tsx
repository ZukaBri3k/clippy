import { useEffect, useId, useState, type ReactNode } from "react";
import { Check, CircleQuestionMark, Copy } from "lucide-react";

import { ErrorAlert } from "@/components/error-alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { clipsPrompt, type Platform, type Project } from "@/lib/engine";
import { platforms, savedPlatforms, savePlatforms } from "@/lib/platforms";

/** How to have the clips of the project found by an LLM, with the prompt to send. */
export function ClipsHelp({ project }: { project: Project }) {
  const [open, setOpen] = useState(false);
  /** For a project without a link. Not saved: only kept while the project is on screen. */
  const [link, setLink] = useState("");

  return (
    <>
      <Button
        variant="ghost"
        size="icon"
        title="Trouver des clips avec un LLM"
        aria-label="Trouver des clips avec un LLM"
        onClick={() => setOpen(true)}
      >
        <CircleQuestionMark />
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-xl">
          <DialogTitle>Trouver des clips avec un LLM</DialogTitle>
          <DialogDescription>
            ChatGPT, Claude ou un autre choisit les meilleurs passages, et
            clippy les importe.
          </DialogDescription>
          <Steps
            reference={project.reference}
            link={link}
            onLinkChange={setLink}
          />
        </DialogContent>
      </Dialog>
    </>
  );
}

function Steps({
  reference,
  link,
  onLinkChange,
}: {
  reference: string | null;
  link: string;
  onLinkChange: (link: string) => void;
}) {
  const id = useId();
  const [chosen, setChosen] = useState(savedPlatforms);
  const prompt = usePrompt(reference ?? link, chosen);
  const { copied, failed, copy } = useCopy(prompt);

  return (
    <ol className="flex flex-col gap-5">
      <Step number={1} title="Choisissez où publier les clips">
        <PlatformChoice
          chosen={chosen}
          onChange={(next) => {
            setChosen(next);
            savePlatforms(next);
          }}
        />
        <p className="text-muted-foreground">
          Le prompt demande un texte et des hashtags adaptés à chaque
          plateforme.
        </p>
      </Step>
      <Step number={2} title="Copiez le prompt">
        {reference ? (
          <p className="text-muted-foreground">
            Le lien YouTube de ce projet est déjà dedans.
          </p>
        ) : (
          <div className="flex flex-col gap-2">
            <Label htmlFor={`${id}-link`}>Lien YouTube de la vidéo</Label>
            <Input
              id={`${id}-link`}
              value={link}
              placeholder="https://www.youtube.com/watch?v=…"
              inputMode="url"
              spellCheck={false}
              autoCorrect="off"
              autoCapitalize="off"
              onChange={(event) => onLinkChange(event.target.value)}
            />
            <p className="text-muted-foreground">
              Ce projet n'a pas de lien. Collez-le ici, il sera ajouté au
              prompt.
            </p>
          </div>
        )}
        <Textarea
          aria-label="Prompt"
          className="h-36 resize-y"
          value={prompt ?? ""}
          readOnly
        />
        {failed && (
          <ErrorAlert
            error={{
              title: "Le prompt n'a pas pu être copié",
              text: "Sélectionnez le texte ci-dessus, puis copiez-le.",
            }}
          />
        )}
        <Button className="self-start" disabled={!prompt} onClick={copy}>
          {copied ? <Check /> : <Copy />}
          <span aria-live="polite">
            {copied ? "Prompt copié" : "Copier le prompt"}
          </span>
        </Button>
      </Step>
      <Step number={3} title="Envoyez-le à votre LLM">
        <p className="text-muted-foreground">
          Il doit avoir un navigateur, pour lire le transcript de la vidéo.
        </p>
      </Step>
      <Step number={4} title="Copiez le bloc JSON de sa réponse">
        <p className="text-muted-foreground">
          Seulement ce bloc. Le top 3, en dessous, sert à la publication.
        </p>
      </Step>
      <Step number={5} title="Collez-le dans clippy">
        <p className="text-muted-foreground">
          Dans « Clips », cliquez sur « Importer… », puis collez le JSON.
        </p>
      </Step>
    </ol>
  );
}

function PlatformChoice({
  chosen,
  onChange,
}: {
  chosen: Platform[];
  onChange: (chosen: Platform[]) => void;
}) {
  return (
    <div
      role="group"
      aria-label="Plateformes"
      className="flex flex-wrap gap-x-5 gap-y-2"
    >
      {platforms.map(({ value, label }) => {
        const checked = chosen.includes(value);
        const last = checked && chosen.length === 1;
        return (
          <label
            key={value}
            className="flex items-center gap-2"
            title={last ? "Il faut au moins une plateforme" : undefined}
          >
            <input
              type="checkbox"
              className="size-4 accent-primary"
              checked={checked}
              disabled={last}
              onChange={() =>
                onChange(
                  checked
                    ? chosen.filter((platform) => platform !== value)
                    : [...chosen, value],
                )
              }
            />
            {label}
          </label>
        );
      })}
    </div>
  );
}

function Step({
  number,
  title,
  children,
}: {
  number: number;
  title: string;
  children: ReactNode;
}) {
  return (
    <li className="flex gap-3">
      <span
        aria-hidden
        className="flex size-6 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-medium tabular-nums"
      >
        {number}
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-2 pt-0.5">
        <h3 className="font-medium">{title}</h3>
        {children}
      </div>
    </li>
  );
}

/** `null` until the engine gives it. */
function usePrompt(link: string, chosen: Platform[]) {
  const [prompt, setPrompt] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    void clipsPrompt(link, chosen).then((text) => {
      if (current) setPrompt(text);
    });
    return () => {
      current = false;
    };
  }, [link, chosen]);
  return prompt;
}

function useCopy(text: string | null) {
  /** The text that was copied: another one still has to be. */
  const [copiedText, setCopiedText] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  async function copy() {
    if (text === null) return;
    try {
      await navigator.clipboard.writeText(text);
      setCopiedText(text);
      setFailed(false);
    } catch {
      setCopiedText(null);
      setFailed(true);
    }
  }

  return {
    copied: text !== null && copiedText === text,
    failed,
    copy: () => void copy(),
  };
}
