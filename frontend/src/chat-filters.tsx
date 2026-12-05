import { useState } from "react";
import { replaceEqualDeep, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { readableQueryData, api, ApiError } from "./lib/api";
import { allChatCategories, latestChatDisplay, type ChatCategory, type ChatDisplayOptions, type ChatDisplaySettings, type ChatFilter } from "./lib/chat-categories";
import { chatCategoryCopy, chatCopy } from "./lib/chat-copy";
import { useCopy } from "./lib/locale";
import { useLiveView } from "./lib/live-views";
import { useSession } from "./lib/session";
import { Button } from "./components/ui/button";
import { RequestErrorText } from "./request-error-text";

const path = "/api/preferences/chat";
const chatPreferencesKey = (scope: string | null) => ["chat-preferences", scope] as const;

export function useChatDisplay() {
  const session = useSession();
  const access = readableQueryData(session);
  const csrf = session.error ? "" : access?.csrf_token ?? "";
  const scope = access?.cache_scope ?? null;
  const cache = useQueryClient();
  const key = chatPreferencesKey(scope);
  const signedIn = !!access?.user && scope !== null;
  const [search, setSearch] = useState("");
  const live = useLiveView({ topic: "chat_preferences" }, key, signedIn);
  const prefs = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<ChatDisplayOptions>(path, { signal, cacheScope: scope }),
    enabled: signedIn,
    refetchInterval: signedIn && !live ? 15000 : false,
    refetchOnWindowFocus: !live,
    structuralSharing: (previous, next) => replaceEqualDeep(previous, latestChatDisplay(
      previous as ChatDisplayOptions | undefined, next as ChatDisplayOptions,
    )),
  });
  const write = useMutation({
    mutationFn: ({ settings, scope, csrf }: { settings: ChatDisplaySettings; scope: string; csrf: string }) => api<ChatDisplayOptions>(path, {
      cacheScope: scope,
      method: "PUT", headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify(settings),
    }),
    onSuccess: (data, { scope }) => cache.setQueryData(chatPreferencesKey(scope), data),
    onError: (error, { scope }) => {
      if (error instanceof ApiError && error.status === 409) {
        return cache.invalidateQueries({ queryKey: chatPreferencesKey(scope), exact: true });
      }
    },
  });
  const preferences = readableQueryData(prefs);
  const settings = preferences?.settings;
  const filter: ChatFilter = { categories: settings?.categories ?? allChatCategories, search };
  return {
    filter, setSearch,
    options: (preferences?.available ?? allChatCategories).filter((category) => allChatCategories.includes(category)),
    disabled: !settings || !csrf || !!prefs.error || access?.user?.locked === true || write.isPending,
    error: write.error ?? (!preferences ? prefs.error : null),
    toggle(category: ChatCategory) {
      if (!settings || !scope) return;
      const categories = settings.categories.includes(category)
        ? settings.categories.filter((item) => item !== category) : [...settings.categories, category];
      write.mutate({ settings: { ...settings, categories }, scope, csrf });
    },
    reload() { write.reset(); void prefs.refetch(); },
  };
}

export function ChatFilterControls({ display }: { display: ReturnType<typeof useChatDisplay> }) {
  const t = useCopy(chatCopy);
  const categoryName = useCopy(chatCategoryCopy);
  return <div className="stack">
    <div className="filter-bar chat-filters">
      <div className="chat-channel-pills" role="group" aria-label={t("categories")}>
        {display.options.map((category) => {
          const active = display.filter.categories.includes(category);
          return (
            <Button
              key={category}
              type="button"
              size="xs"
              variant={active ? "secondary" : "ghost"}
              aria-pressed={active}
              disabled={display.disabled}
              onClick={() => display.toggle(category)}
            >
              {categoryName(category)}
            </Button>
          );
        })}
      </div>
      <div className="filter-search">
        <input type="search" aria-label={t("search")} placeholder={t("search")} autoComplete="off"
          value={display.filter.search} onChange={(event) => display.setSearch(event.target.value)} />
      </div>
    </div>
    {display.error && <p role="alert"><span><RequestErrorText error={display.error} /></span>{" "}
      <Button variant="outline" size="sm" onClick={display.reload}>{t("reloadFilters")}</Button>
    </p>}
  </div>;
}
