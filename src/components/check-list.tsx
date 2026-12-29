import type { ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";

import { ModelDownloadButton } from "@/components/model-download";
import { StatusIcon } from "@/components/status-icon";
import { Button } from "@/components/ui/button";
import type { ModelDownload } from "@/hooks/use-model-download";
import {
  dependencyTexts,
  describeProblem,
  impactTexts,
} from "@/lib/diagnostic-texts";
import type { Check, Impact, Problem } from "@/lib/engine";

const isAvailable = ({ status }: Check) => status.state === "available";

/** What is missing comes first. */
export function CheckList({
  checks,
  modelDownload,
}: {
  checks: Check[];
  modelDownload: ModelDownload;
}) {
  const sorted = [...checks].sort(
    (a, b) => Number(isAvailable(a)) - Number(isAvailable(b)),
  );
  return (
    <ul className="divide-y">
      {sorted.map((check) => (
        <CheckItem
          key={check.dependency}
          check={check}
          modelDownload={modelDownload}
        />
      ))}
    </ul>
  );
}

function CheckItem({
  check: { dependency, impact, status },
  modelDownload,
}: {
  check: Check;
  modelDownload: ModelDownload;
}) {
  const { name, role } = dependencyTexts[dependency];
  const available = status.state === "available";

  return (
    <li
      className="flex gap-3 py-2.5 first:pt-0 last:pb-0"
      title={available ? (status.path ?? undefined) : undefined}
    >
      <StatusIcon ok={available} />
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-baseline justify-between gap-x-4">
          <span className="font-medium">{name}</span>
          {available && (
            <span className="text-xs text-muted-foreground">
              {status.version ? `Version ${status.version}` : "Disponible"}
            </span>
          )}
        </div>
        <p className="text-muted-foreground">{role}</p>
        {!available && (
          <ProblemDetails problem={status.problem} impact={impact}>
            {dependency === "whisperModel" && (
              <ModelDownloadButton {...modelDownload} />
            )}
          </ProblemDetails>
        )}
      </div>
    </li>
  );
}

function ProblemDetails({
  problem,
  impact,
  children,
}: {
  problem: Problem;
  impact: Impact;
  /** What repairs it from here. */
  children: ReactNode;
}) {
  const { title, remedy } = describeProblem(problem);
  const { link } = remedy;

  return (
    <div className="mt-2 flex flex-col gap-1.5 rounded-lg bg-muted p-3">
      <p>
        <span className="font-medium text-destructive">{title}.</span>{" "}
        {impactTexts[impact]}
      </p>
      <p>{remedy.text}</p>
      {remedy.command && (
        <code className="w-fit rounded bg-background px-2 py-1 font-mono text-xs select-all">
          {remedy.command}
        </code>
      )}
      {children}
      {link && (
        <Button
          variant="outline"
          size="sm"
          className="w-fit"
          onClick={() => void openUrl(link.url)}
        >
          {link.label}
          <ExternalLink />
        </Button>
      )}
    </div>
  );
}
