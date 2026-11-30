import { useQuery } from "@tanstack/react-query";
import { api } from "./api";

export type CharacterPageStyle = "full" | "simple";
export type NavigationIconStyle = "standard" | "soft_color" | "color_badge";
export type Appearance = {
  revision: number;
  character_page: CharacterPageStyle;
  icon_style: NavigationIconStyle;
};

export const appearancePath = "/api/preferences/appearance";
export const appearanceKey = ["appearance-preferences"];

export function useAppearance(enabled = true) {
  return useQuery({
    queryKey: appearanceKey,
    queryFn: () => api<Appearance>(appearancePath),
    enabled,
    refetchInterval: 30000,
  });
}
