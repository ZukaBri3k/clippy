import { useId, useState, type FormEvent } from "react";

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
      <Label htmlFor={id}>
        Ou collez un lien YouTube ou l'adresse d'un fichier vidéo
      </Label>
      <div className="flex gap-2">
        <Input
          id={id}
          value={address}
          placeholder="https://www.youtube.com/watch?v=…"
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
        La vidéo est téléchargée dans les données de l'application. N'importez
        que des vidéos que vous avez le droit d'utiliser.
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
