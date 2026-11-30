import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "./lib/api";
import { allChatCategories, chatCategories, type ChatCategory, type ChatFilter } from "./lib/chat-categories";
import { useSession } from "./lib/session";
import { Button } from "./components/ui/button";

type Settings = { revision: number; categories: ChatCategory[] };
type Options = { settings: Settings; available: ChatCategory[] };
const path = "/api/preferences/chat";

export function useChatDisplay() {
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const cache = useQueryClient();
  const key = ["chat-preferences", session.data?.cache_scope];
  const [search, setSearch] = useState("");
  const prefs = useQuery({ queryKey: key, queryFn: () => api<Options>(path), enabled: !!session.data?.user });
  const write = useMutation({
    mutationFn: (settings: Settings) => api<Options>(path, {
      method: "PUT", headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify(settings),
    }),
    onSuccess: (data) => cache.setQueryData(key, data),
  });
  const settings = prefs.data?.settings;
  const filter: ChatFilter = { categories: settings?.categories ?? allChatCategories, search };
  return {
    filter, setSearch,
    options: (prefs.data?.available ?? allChatCategories).filter((category) => Object.hasOwn(chatCategories, category)),
    disabled: !settings || !csrf || session.data?.user?.locked === true || write.isPending,
    error: write.error ?? prefs.error,
    toggle(category: ChatCategory) {
      if (!settings) return;
      const categories = settings.categories.includes(category)
        ? settings.categories.filter((item) => item !== category) : [...settings.categories, category];
      write.mutate({ ...settings, categories });
    },
    reload() { write.reset(); void prefs.refetch(); },
  };
}

export function ChatFilterControls({ display }: { display: ReturnType<typeof useChatDisplay> }) {
  return <>
    <div className="actions chat-filters">
      <label>Search the chat <input type="search" autoComplete="off" value={display.filter.search}
        onChange={(event) => display.setSearch(event.target.value)} /></label>
      <details>
        <summary>Tabs</summary>
        <fieldset disabled={display.disabled}>
          <legend>Chat categories</legend>
          {display.options.map((category) => <label key={category}>
            <input type="checkbox" checked={display.filter.categories.includes(category)}
              onChange={() => display.toggle(category)} />
            {chatCategories[category]}
          </label>)}
        </fieldset>
      </details>
    </div>
    {display.error && <p role="alert">{display.error.message}{" "}
      <Button variant="outline" onClick={display.reload}>Reload chat filters</Button>
    </p>}
  </>;
}
