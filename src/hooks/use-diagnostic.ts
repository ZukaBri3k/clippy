import { useCallback, useEffect, useState } from "react";

import { diagnose, type Diagnostic } from "@/lib/engine";

/** The state of the dependencies, checked when the application starts. */
export function useDiagnostic() {
  const [diagnostic, setDiagnostic] = useState<Diagnostic | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [checking, setChecking] = useState(true);

  const run = useCallback(async (request: () => Promise<Diagnostic>) => {
    setChecking(true);
    setError(null);
    try {
      setDiagnostic(await request());
    } catch (reason) {
      setError(String(reason));
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    void run(diagnose);
  }, [run]);

  return { diagnostic, error, checking, run, setDiagnostic };
}
