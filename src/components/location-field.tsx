import { Button } from "@/components/ui/button";

type LocationFieldProps = {
  label: string;
  path: string | null;
  /** Shown when no path is chosen. */
  placeholder: string;
  /** Label of the button that forgets the chosen path. */
  resetLabel: string;
  warning?: string;
  disabled: boolean;
  onChoose: () => void;
  onReset: () => void;
};

export function LocationField(props: LocationFieldProps) {
  return (
    <div className="flex flex-col gap-2">
      <span className="font-medium">{props.label}</span>
      {props.path ? (
        <span className="font-mono text-xs break-all">{props.path}</span>
      ) : (
        <span className="text-muted-foreground">{props.placeholder}</span>
      )}
      {props.warning && <p className="text-destructive">{props.warning}</p>}
      <div className="flex flex-wrap gap-2">
        <Button
          variant="outline"
          size="sm"
          disabled={props.disabled}
          onClick={props.onChoose}
          aria-label={`Choisir : ${props.label}`}
        >
          Choisir…
        </Button>
        {props.path && (
          <Button
            variant="ghost"
            size="sm"
            disabled={props.disabled}
            onClick={props.onReset}
          >
            {props.resetLabel}
          </Button>
        )}
      </div>
    </div>
  );
}
