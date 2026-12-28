import { useId, useState, type FormEvent } from "react";
import { Link2 } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import type { ImportProgress } from "@/lib/engine";
import { formatSize } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

export function UrlImport({
  disabled,
  submit,
}: {
  disabled: boolean;
  /** Returns whether the address can be cleared. */
  submit: (address: string) => Promise<boolean>;
}) {
  const id = useId();
  const [address, setAddress] = useState("");

  async function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (await submit(address)) setAddress("");
  }

  return (
    <form
      className="flex w-full max-w-xl flex-col gap-2 text-left"
      onSubmit={(event) => void onSubmit(event)}
    >
      <Label htmlFor={id}>Ou collez l'adresse d'un fichier vidéo</Label>
      <div className="flex gap-2">
        <Input
          id={id}
          value={address}
          placeholder="https://…/video.mp4"
          inputMode="url"
          spellCheck={false}
          autoCorrect="off"
          autoCapitalize="off"
          disabled={disabled}
          onChange={(event) => setAddress(event.target.value)}
        />
        <Button
          type="submit"
          variant="outline"
          disabled={disabled || address.trim() === ""}
        >
          Importer
        </Button>
      </div>
      <p className="text-xs text-muted-foreground">
        La vidéo est téléchargée dans les données de l'application. Un lien
        YouTube est seulement gardé comme référence.
      </p>
    </form>
  );
}

export function DownloadProgress({ progress }: { progress: ImportProgress }) {
  if (progress.step === "analysing") return null;
  const { received, total } = progress;
  return (
    <div className="flex w-full max-w-xl flex-col gap-1">
      <div
        role="progressbar"
        aria-label="Téléchargement de la vidéo"
        aria-valuemin={0}
        aria-valuemax={total ?? undefined}
        aria-valuenow={total === null ? undefined : received}
        className="h-2 overflow-hidden rounded-full bg-muted-foreground/20"
      >
        <div
          className={cn(
            "h-full rounded-full bg-primary",
            total === null && "w-full animate-pulse opacity-30",
          )}
          style={total ? { width: `${(received / total) * 100}%` } : undefined}
        />
      </div>
      <p className="text-muted-foreground tabular-nums">
        {total === null
          ? formatSize(received)
          : `${formatSize(received)} sur ${formatSize(total)}`}
      </p>
    </div>
  );
}

/** Explains what a YouTube link is used for, and asks for the file. */
export function PendingReference({
  link,
  disabled,
  attach,
  forget,
}: {
  link: string;
  disabled: boolean;
  /** Gives the link to the open project, absent when there is none. */
  attach?: () => void;
  forget: () => void;
}) {
  return (
    <Alert>
      <Link2 />
      <AlertTitle>Fournissez le fichier de cette vidéo YouTube</AlertTitle>
      <AlertDescription className="flex min-w-0 flex-col gap-1">
        <p>
          YouTube ne donne pas accès au fichier de la vidéo, et clippy ne la
          télécharge pas. Déposez ou choisissez le fichier source : le lien sera
          enregistré comme référence dans le nouveau projet.
        </p>
        <p className="font-mono text-xs break-all">{link}</p>
        <div className="flex flex-wrap gap-2">
          {attach && (
            <Button
              variant="outline"
              size="sm"
              disabled={disabled}
              onClick={attach}
            >
              Associer au projet ouvert
            </Button>
          )}
          <Button
            variant="ghost"
            size="sm"
            disabled={disabled}
            onClick={forget}
          >
            Oublier ce lien
          </Button>
        </div>
      </AlertDescription>
    </Alert>
  );
}
