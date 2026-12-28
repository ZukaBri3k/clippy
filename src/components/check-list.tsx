import { openUrl } from "@tauri-apps/plugin-opener";
import { CircleCheck, CircleX, ExternalLink } from "lucide-react";

import { Button } from "@/components/ui/button";
import {
  dependencyTexts,
  describeProblem,
  impactTexts,
} from "@/lib/diagnostic-texts";
import type { Check, Impact, Problem } from "@/lib/engine";

export function CheckList({ checks }: { checks: Check[] }) {
  return (
    <ul className="divide-y">
      {checks.map((check) => (
        <CheckItem key={check.dependency} check={check} />
      ))}
    </ul>
  );
}

function CheckItem({ check: { dependency, impact, status } }: { check: Check }) {
  const { name, role } = dependencyTexts[dependency];
  const available = status.state === "available";

  return (
    <li className="flex gap-3 py-3 first:pt-0 last:pb-0">
      {available ? (
        <CircleCheck className="mt-0.5 size-4 shrink-0 text-emerald-600" />
      ) : (
        <CircleX className="mt-0.5 size-4 shrink-0 text-destructive" />
      )}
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
        {available ? (
          status.path && (
            <p className="mt-1 font-mono text-xs break-all text-muted-foreground">
              {status.path}
            </p>
          )
        ) : (
          <ProblemDetails problem={status.problem} impact={impact} />
        )}
      </div>
    </li>
  );
}

function ProblemDetails({
  problem,
  impact,
}: {
  problem: Problem;
  impact: Impact;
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
