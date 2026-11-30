import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { useSession } from "./lib/session";
import { goldAmount, todayGoldKey, useTodayGold } from "./lib/gold";

type Selection = {
  revision: number;
  aggregation: "summed" | "by_group";
  excluded: number[];
  components: { picked_up: boolean; other: boolean };
};
type GoldPreferences = Selection & {
  characters: { id: number; name: string; server: string }[];
};

const path = "/api/preferences/gold";
const queryKey = ["gold-preferences"];
const modes = [["summed", "All summed"], ["by_group", "By group"]] as const;
const counts = [
  ["picked_up", "Picked up", "Amounts from phBot’s pickup log."],
  ["other", "Other", "Remaining balance change, including gold with no matching log entry."],
] as const;

export function Preferences() {
  const { data: session } = useSession();
  const cache = useQueryClient();
  const today = useTodayGold();
  const [draft, setDraft] = useState<Selection>();
  const query = useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: () => api<GoldPreferences>(path),
  });
  const save = useMutation({
    mutationFn: (selection: Selection) =>
      api<Selection>(path, {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": session?.csrf_token ?? "",
        },
        body: JSON.stringify(selection),
      }),
    onSuccess: (saved) => {
      cache.setQueryData<GoldPreferences>(queryKey, (previous) =>
        previous && { ...saved, characters: previous.characters },
      );
      setDraft(undefined);
      void cache.invalidateQueries({ queryKey });
      void cache.invalidateQueries({ queryKey: ["daily-summary"] });
      void cache.invalidateQueries({ queryKey: ["gold-history"] });
      void cache.invalidateQueries({ queryKey: todayGoldKey });
    },
  });
  const data = query.data;
  const selection = draft ?? (data && {
    revision: data.revision,
    aggregation: data.aggregation,
    excluded: data.excluded,
    components: data.components,
  });
  const readOnly = session?.user?.locked || save.isPending;
  return (
    <>
      <h1>Preferences</h1>
      <section className="panel" aria-labelledby="gold-preferences-title">
        <h2 id="gold-preferences-title">Gold</h2>
        {query.error && <p role="alert">{query.error.message}</p>}
        {query.isPending && <p role="status">Loading gold preferences…</p>}
        {data && selection && (
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              if (!draft || readOnly) return;
              save.mutate({
                revision: draft.revision,
                aggregation: draft.aggregation,
                components: draft.components,
                excluded: data.characters
                  .filter((c) => draft.excluded.includes(c.id))
                  .map((c) => c.id),
              });
            }}
          >
            <fieldset disabled={readOnly}>
              <legend>Count in gold totals</legend>
              <div className="stack">
                {counts.map(([key, label, description]) => (
                  <div key={key}>
                    <label>
                      <input
                        type="checkbox"
                        checked={selection.components[key]}
                        onChange={(event) => setDraft({
                          ...selection,
                          components: { ...selection.components, [key]: event.target.checked },
                        })}
                      />{" "}{label} · {goldAmount(today.data?.components?.[key])} today
                    </label>
                    <p>{description}</p>
                  </div>
                ))}
              </div>
            </fieldset>
            {today.error && <p role="alert">{today.error.message}</p>}
            {today.data && <p>Saved gold total today · {goldAmount(today.data.change)}</p>}
            <fieldset disabled={readOnly}>
              <legend>On the roster</legend>
              <div className="actions">
                {modes.map(([value, label]) => (
                  <label key={value}>
                    <input
                      type="radio"
                      name="gold-aggregation"
                      checked={selection.aggregation === value}
                      onChange={() => setDraft({ ...selection, aggregation: value })}
                    />{" "}{label}
                  </label>
                ))}
              </div>
            </fieldset>
            <fieldset disabled={readOnly}>
              <legend>Leave out of roster and history gold</legend>
              <p>These characters keep their individual gold history and their other progress totals.</p>
              <div className="stack">
                {data.characters.length === 0 && <p>No accessible characters yet.</p>}
                {data.characters.map((c) => (
                  <label key={c.id}>
                    <input
                      type="checkbox"
                      checked={selection.excluded.includes(c.id)}
                      onChange={(event) => {
                        const excluded = event.target.checked
                          ? [...selection.excluded, c.id]
                          : selection.excluded.filter((id) => id !== c.id);
                        setDraft({ ...selection, excluded });
                      }}
                    />{" "}{c.name} · {c.server}
                  </label>
                ))}
              </div>
            </fieldset>
            <div className="actions">
              <Button type="submit" disabled={!draft || readOnly}>Save gold preferences</Button>
              {draft && (
                <Button
                  type="button"
                  variant="outline"
                  disabled={save.isPending}
                  onClick={() => {
                    setDraft(undefined);
                    save.reset();
                    void query.refetch();
                  }}
                >
                  Discard and reload
                </Button>
              )}
            </div>
            {save.error && <p role="alert">{save.error.message}</p>}
            {save.isSuccess && !draft && <p role="status">Gold preferences saved.</p>}
          </form>
        )}
      </section>
    </>
  );
}
