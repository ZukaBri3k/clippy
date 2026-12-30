import type { Platform } from "@/lib/engine";

export const platforms: { value: Platform; label: string }[] = [
  { value: "tikTok", label: "TikTok" },
  { value: "instagram", label: "Instagram" },
  { value: "youtubeShorts", label: "YouTube" },
];

const KEY = "platforms";

/** The last choice, whatever the project. All of them at first. */
export function savedPlatforms(): Platform[] {
  const saved = localStorage.getItem(KEY)?.split(",") ?? [];
  const known = platforms
    .map(({ value }) => value)
    .filter((value) => saved.includes(value));
  return known.length > 0 ? known : platforms.map(({ value }) => value);
}

export function savePlatforms(chosen: Platform[]) {
  localStorage.setItem(KEY, chosen.join(","));
}
