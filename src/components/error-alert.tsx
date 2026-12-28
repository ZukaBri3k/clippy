import { CircleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import type { ErrorText } from "@/lib/project-texts";

export function ErrorAlert({ error }: { error: ErrorText }) {
  return (
    <Alert variant="destructive">
      <CircleAlert />
      <AlertTitle>{error.title}</AlertTitle>
      <AlertDescription className="break-words">{error.text}</AlertDescription>
    </Alert>
  );
}
