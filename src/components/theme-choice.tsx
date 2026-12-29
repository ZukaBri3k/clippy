import { useState } from "react";
import { Monitor, Moon, Sun } from "lucide-react";

import { Button } from "@/components/ui/button";
import { savedTheme, saveTheme, type Theme } from "@/lib/theme";

const themes = [
  { value: "light", label: "Clair", Icon: Sun },
  { value: "dark", label: "Sombre", Icon: Moon },
  { value: "system", label: "Système", Icon: Monitor },
] as const;

export function ThemeChoice() {
  const [theme, setTheme] = useState<Theme>(savedTheme);
  return (
    <div role="group" aria-label="Apparence" className="flex gap-1">
      {themes.map(({ value, label, Icon }) => (
        <Button
          key={value}
          variant={value === theme ? "secondary" : "ghost"}
          aria-pressed={value === theme}
          onClick={() => {
            setTheme(value);
            saveTheme(value);
          }}
        >
          <Icon />
          {label}
        </Button>
      ))}
    </div>
  );
}
