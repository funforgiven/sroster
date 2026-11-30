import { useQuery } from "@tanstack/react-query";
import { api } from "./api";

export type CharacterPageStyle = "full" | "simple";
export type Appearance = { revision: number; character_page: CharacterPageStyle };

export const appearancePath = "/api/preferences/appearance";
export const appearanceKey = ["appearance-preferences"];

export function useAppearance() {
  return useQuery({
    queryKey: appearanceKey,
    queryFn: () => api<Appearance>(appearancePath),
    refetchInterval: 30000,
  });
}
