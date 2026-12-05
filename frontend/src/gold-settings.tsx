import { useState } from "react";
import { Popover } from "@base-ui/react/popover";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import { api, readableQueryData } from "./lib/api";
import { goldAmount, goldComponents, todayGoldKey, useTodayGold, type GoldSelection } from "./lib/gold";
import { goldComponentHelp, goldPreferencesCopy } from "./lib/gold-preferences-copy";
import { goldHistoryCopy } from "./lib/history-measurement-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useLiveView } from "./lib/live-views";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";
import { GroupedCharacterChoices } from "./roster-character-choices";

type Selection = {
  revision: number;
  aggregation: "summed" | "by_group";
  excluded: number[];
  components: GoldSelection;
};
type CharacterChoice = { id: number; name: string; server: string };
type GoldPreferences = Selection & { characters: CharacterChoice[] };

const path = "/api/preferences/gold";
const modes = ["summed", "by_group"] as const;

export function GoldSettings() {
  const t = useCopy(goldPreferencesCopy);
  const source = useCopy(goldHistoryCopy);
  const help = useCopy(goldComponentHelp);
  const locale = useLocale();
  const { data: session } = useSession();
  const cache = useQueryClient();
  const today = useTodayGold();
  const [draft, setDraft] = useState<Selection>();
  const queryKey = ["gold-preferences", session?.cache_scope ?? null];
  const live = useLiveView({ topic: "gold_preferences" }, queryKey, !!session?.user);
  const query = useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<GoldPreferences>(path, { signal }),
    enabled: !!session?.user,
    refetchInterval: live ? false : 15000,
    refetchOnWindowFocus: !live,
  });
  const save = useMutation({
    mutationFn: (selection: Selection) => api<Selection>(path, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": session?.csrf_token ?? "" },
      body: JSON.stringify(selection),
    }),
    onSuccess: (saved) => {
      cache.setQueryData<GoldPreferences>(queryKey, (previous) =>
        previous && previous.revision <= saved.revision ? { ...saved, characters: previous.characters } : previous);
      setDraft(undefined);
      void cache.invalidateQueries({ queryKey });
      void cache.invalidateQueries({ queryKey: ["daily-summary"] });
      void cache.invalidateQueries({ queryKey: ["gold-history"] });
      void cache.invalidateQueries({ queryKey: todayGoldKey });
    },
  });
  const data = readableQueryData(query);
  const selection = draft ?? (data && {
    revision: data.revision, aggregation: data.aggregation, excluded: data.excluded, components: data.components,
  });
  const totals = readableQueryData(today);
  const staleDraft = !!draft && !!data && draft.revision !== data.revision;
  const readOnly = !data || !session?.csrf_token || !!session?.user?.locked || save.isPending || staleDraft;
  function update(patch: Partial<Omit<Selection, "revision">>) {
    if (selection && !readOnly) setDraft({ ...selection, ...patch });
  }

  return <section className="panel" aria-labelledby="gold-preferences-title" lang={locale}>
    <h2 id="gold-preferences-title">{t("title")}</h2>
    <p>{t("help")}</p>
    {!data && query.error && <p role="alert"><RequestErrorText error={query.error} /></p>}
    {query.isPending && <p role="status">{t("loading")}</p>}
    <form className="stack" onSubmit={(event) => {
      event.preventDefault();
      if (!draft || !data || readOnly || query.isError) return;
      save.mutate({ ...draft, excluded: data.characters.filter((c) => draft.excluded.includes(c.id)).map((c) => c.id) });
    }}>
      <fieldset disabled={readOnly}>
        <table className="gold-preference-table">
          <thead>
            <tr><th scope="col">{t("count")}</th><th scope="col" className="gold-preference-amount">{t("today")}</th></tr>
          </thead>
          <tbody>
            {goldComponents.filter((key) => !data || Object.hasOwn(data.components, key)).map((key) => <tr key={key}>
              <th scope="row">
                <label className="gold-preference-choice">
                  <input type="checkbox" aria-describedby={`gold-${key}-help`} checked={selection?.components[key] ?? false}
                    onChange={(event) => {
                      if (selection) update({ components: { ...selection.components, [key]: event.target.checked } });
                    }} />
                  {source(key)}
                </label>
                <small className="muted" id={`gold-${key}-help`}>{help(key)}</small>
              </th>
              <td className="gold-preference-amount">{goldAmount(totals?.components?.[key], locale)}</td>
            </tr>)}
          </tbody>
          <tfoot>
            <tr><th scope="row">{t("savedTotal")}</th>
              <td className="gold-preference-amount">{goldAmount(totals?.change, locale)}</td></tr>
          </tfoot>
        </table>
      </fieldset>
      {!totals && today.error && <p role="alert"><RequestErrorText error={today.error} /></p>}
      <fieldset disabled={readOnly}>
        <legend>{t("roster")}</legend>
        <div className="actions">
          {modes.map((value) => <label key={value}>
            <input type="radio" name="gold-aggregation" checked={selection?.aggregation === value}
              onChange={() => update({ aggregation: value })} />{" "}{t(value)}
          </label>)}
        </div>
      </fieldset>
      <GoldExclusions characters={data?.characters ?? []} excluded={selection?.excluded ?? []} disabled={readOnly}
        loading={query.isPending} onChange={(excluded) => update({ excluded })} />
      {staleDraft && <p role="alert">{t("staleDraft")}</p>}
      <div className="actions">
        <Button type="submit" disabled={!draft || readOnly || query.isError}>{t("save")}</Button>
        {draft && <Button type="button" variant="outline" disabled={save.isPending} onClick={() => {
          setDraft(undefined);
          save.reset();
          void query.refetch();
        }}>{t("discard")}</Button>}
      </div>
      {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
      {save.isSuccess && !draft && <p role="status">{t("saved")}</p>}
    </form>
  </section>;
}

function GoldExclusions({ characters, excluded, disabled, loading, onChange }: {
  characters: CharacterChoice[]; excluded: number[]; disabled: boolean; loading: boolean;
  onChange: (excluded: number[]) => void;
}) {
  const t = useCopy(goldPreferencesCopy);
  const locale = useLocale();
  const active = characters.filter(({ id }) => excluded.includes(id));
  const selection = active.length === 0 ? t("none")
    : active.length === 1 ? `${active[0].name} · ${active[0].server}`
    : t("selected", { count: active.length.toLocaleString(locale) });
  return <fieldset disabled={disabled}>
    <legend>{t("exclude")}</legend>
    <p id="gold-exclusions-help">{t("exclusionHelp")}</p>
    <Popover.Root modal="trap-focus">
      <Popover.Trigger type="button" className={buttonVariants({ variant: "outline" })} disabled={disabled}
        aria-label={t("chooseExclusions", { selection })} aria-describedby="gold-exclusions-help">
        {selection}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner className="gold-exclusion-position" align="start" sideOffset={6} collisionPadding={8}>
          <Popover.Popup className="gold-exclusion-popup" lang={locale}>
            <Popover.Title>{t("exclude")}</Popover.Title>
            {loading ? <p role="status">{t("loading")}</p> : characters.length === 0 ? <p>{t("empty")}</p>
              : <div className="gold-exclusion-choices">
                <GroupedCharacterChoices characters={characters} render={({ id, name, server }) => <label className="gold-preference-choice">
                  <input type="checkbox" checked={excluded.includes(id)} disabled={disabled}
                    onChange={(event) => onChange(event.target.checked ? [...excluded, id] : excluded.filter((value) => value !== id))} />
                  <span>{name} · {server}</span>
                </label>} />
              </div>}
            <Popover.Close type="button" className={buttonVariants({ variant: "ghost" })}>{t("close")}</Popover.Close>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  </fieldset>;
}
