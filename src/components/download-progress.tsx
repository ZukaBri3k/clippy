import type { ImportProgress } from "@/lib/engine";
import { formatSize } from "@/lib/project-texts";

/** How much of a file has arrived. */
export function DownloadProgress({
  label,
  received,
  total,
}: { label: string } & Extract<ImportProgress, { step: "downloading" }>) {
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex justify-between gap-3">
        <span>Téléchargement…</span>
        <span className="text-muted-foreground tabular-nums">
          {total === null
            ? formatSize(received)
            : `${formatSize(received)} sur ${formatSize(total)}`}
        </span>
      </div>
      <progress
        className="h-1.5 w-full accent-primary"
        aria-label={label}
        value={total ? received / total : undefined}
      />
    </div>
  );
}
