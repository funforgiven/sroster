import { useState } from "react";
import { replaceEqualDeep, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, ApiError, type Session } from "./lib/api";
import { consoleCopy, consoleLogCategories, consoleTopicCopy } from "./lib/console-copy";
import { consoleDefaults, consoleTopics, criticalConsole, nativeCategories, setChoice, type ConsolePreferences } from "./lib/console-preferences";
import { useCopy } from "./lib/locale";
import { latestPreferenceRevision } from "./lib/preference-revision";
import { RequestErrorText } from "./request-error-text";

const path = "/api/preferences/console";
const keyFor = (scope: string | null) => ["console-preferences", scope] as const;
export function useConsolePreferences(scope: string | null) {
  return useQuery({
    queryKey: keyFor(scope),
    queryFn: ({ signal }) => api<ConsolePreferences>(path, { signal, cacheScope: scope }),
    enabled: !!scope,
    staleTime: 60_000,
    refetchOnWindowFocus: "always",
    structuralSharing: (prev, next) => replaceEqualDeep(prev, latestPreferenceRevision(prev as ConsolePreferences | undefined, next as ConsolePreferences)),
  });
}

const sources = [["events", "sourceEvents"], ["commands", "sourceCommands"], ["log", "sourceLog"]] as const;
export function ConsoleLogFilters({ saved, session, onSaved }: {
  saved: ConsolePreferences; session: Session; onSaved: () => void;
}) {
  const t = useCopy(consoleCopy);
  const topicName = useCopy(consoleTopicCopy);
  const nativeName = useCopy(consoleLogCategories);
  const cache = useQueryClient();
  const scope = session.cache_scope ?? null;
  const [draft, setDraft] = useState<ConsolePreferences | null>(null);
  const settings = draft ?? saved;
  const write = useMutation({
    mutationFn: (next: ConsolePreferences) => api<ConsolePreferences>(path, {
      cacheScope: scope, method: "PUT", headers: { "Content-Type": "application/json", "X-CSRF-Token": session.csrf_token ?? "" },
      body: JSON.stringify(next),
    }),
    onSuccess(data) {
      cache.setQueryData(keyFor(scope), data);
      onSaved();
    },
    onError(error) {
      if (error instanceof ApiError && error.status === 409) {
        void cache.invalidateQueries({ queryKey: keyFor(scope), exact: true });
      }
    },
  });
  const locked = !scope || !session.csrf_token || !!session.user?.locked || write.isPending;
  const stale = !!draft && draft.revision !== saved.revision;
  return <>
    <div className="actions">
      <Button size="xs" variant="outline" disabled={locked} onClick={() => setDraft(criticalConsole(saved))}>{t("critical")}</Button>
      <Button size="xs" variant="ghost" disabled={locked} onClick={() => setDraft({ ...consoleDefaults, revision: saved.revision })}>{t("defaults")}</Button>
    </div>
    <fieldset className="preference-options" disabled={locked}>
      <legend>{t("topics")}</legend>
      {consoleTopics.map((id) => <label className="checkbox-option" key={id}>
        <input type="checkbox" checked={settings.topics.includes(id)} onChange={(e) =>
          setDraft({ ...settings, topics: setChoice(settings.topics, id, e.target.checked) })} />
        {topicName(id)}
      </label>)}
    </fieldset>
    <fieldset className="preference-options" disabled={locked}>
      <legend>{t("sources")}</legend>
      {sources.map(([id, label]) => <label className="checkbox-option" key={id}>
        <input type="checkbox" checked={settings.sources.includes(id)} onChange={(e) =>
          setDraft({ ...settings, sources: setChoice(settings.sources, id, e.target.checked) })} />
        {t(label)}
      </label>)}
    </fieldset>
    <fieldset className="preference-options" disabled={locked || !settings.sources.includes("log")}>
      <legend>{t("botLogLines")}</legend>
      {nativeCategories.map((id) => <label className="checkbox-option" key={id}>
        <input type="checkbox" checked={settings.log_categories.includes(id)} onChange={(e) =>
          setDraft({ ...settings, log_categories: setChoice(settings.log_categories, id, e.target.checked) })} />
        {nativeName(id)}
      </label>)}
    </fieldset>
    {write.error && <p role="alert"><RequestErrorText error={write.error} /></p>}
    <div className="actions">
      <Button size="sm" disabled={!draft || stale || locked} onClick={() => write.mutate(settings)}>{t("saveFilters")}</Button>
      {(stale || write.error) && <Button size="sm" variant="outline" onClick={() => {
        void cache.fetchQuery({ queryKey: keyFor(scope), queryFn: ({ signal }) => api<ConsolePreferences>(path, { signal, cacheScope: scope }), staleTime: 0 })
          .then(() => { setDraft(null); write.reset(); }).catch(() => {});
      }}>{t("reloadFilters")}</Button>}
    </div>
  </>;
}
