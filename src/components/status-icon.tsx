import { CircleCheck, CircleX } from "lucide-react";

export function StatusIcon({ ok }: { ok: boolean }) {
  return ok ? (
    <CircleCheck className="mt-0.5 size-4 shrink-0 text-emerald-600" />
  ) : (
    <CircleX className="mt-0.5 size-4 shrink-0 text-destructive" />
  );
}
