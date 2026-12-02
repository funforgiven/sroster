import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "./api";
import { useLiveView } from "./live-views";
import type { Locale } from "./locale";
import { useSession } from "./session";

export type CharacterPageStyle = "full" | "simple";
export type NavigationIconStyle = "standard" | "soft_color" | "color_badge";
export type Theme = "light" | "dark" | "system";
export type Appearance = {
  revision: number;
  character_page: CharacterPageStyle;
  icon_style: NavigationIconStyle;
  theme: Theme;
  locale?: Locale;
  alchemy_show_all_items?: boolean;
};
type Update = Pick<Appearance, "revision"> & Partial<Omit<Appearance, "revision">>;
type Save = { update: Update; csrf: string; scope: string | null };

const appearancePath = "/api/preferences/appearance";
const appearanceKey = (scope: string | null) => ["appearance-preferences", scope];

export function useAppearance(enabled = true) {
  const { data: session } = useSession();
  const scope = session?.cache_scope ?? null;
  const queryKey = appearanceKey(scope);
  const active = enabled && !!session?.user && scope !== null;
  const live = useLiveView({ topic: "appearance" }, queryKey, active);
  return useQuery({
    queryKey,
    queryFn: ({ signal }) => api<Appearance>(appearancePath, { signal }),
    enabled: active,
    refetchInterval: active && !live ? 30000 : false,
    refetchOnWindowFocus: !live,
    structuralSharing: (previous, incoming) => {
      // A saved PUT can arrive before an earlier snapshot on the socket.
      const known = previous as Appearance | undefined;
      const next = incoming as Appearance;
      return known && known.revision >= next.revision ? known : next;
    },
  });
}

export function useSaveAppearance() {
  const cache = useQueryClient();
  return useMutation({
    mutationFn: ({ update, csrf }: Save) => api<Appearance>(appearancePath, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify(update),
    }),
    onSuccess: async (next, { scope }) => {
      const queryKey = appearanceKey(scope);
      await cache.cancelQueries({ queryKey });
      cache.setQueryData<Appearance>(queryKey, (current) =>
        current && current.revision > next.revision ? current : next,
      );
    },
    onError: (error, { scope }) => {
      if (error instanceof ApiError && error.status === 409) {
        return cache.invalidateQueries({ queryKey: appearanceKey(scope) });
      }
    },
  });
}
