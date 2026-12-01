import { lazy, Suspense, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useSearch } from "@tanstack/react-router";
import { Compass } from "lucide-react";
import { NavigationIcon } from "./components/navigation-icon";
import { Button } from "./components/ui/button";
import { TourPreferences } from "./guided-tours";
import { ExpiryWarningSettings } from "./expiry-warning-settings";
import { api } from "./lib/api";
import { useSession } from "./lib/session";
import { goldAmount, goldComponents, todayGoldKey, useTodayGold, type GoldSelection } from "./lib/gold";
import { useAppearance, useSaveAppearance, type Appearance } from "./lib/appearance";
import { OverviewLayoutPreferences } from "./overview-layouts";

const DashboardLayoutPreferences = lazy(() => import("./dashboard-layout").then((mod) => ({
  default: mod.DashboardLayoutPreferences,
})));

type Selection = {
  revision: number;
  aggregation: "summed" | "by_group";
  excluded: number[];
  components: GoldSelection;
};
type GoldPreferences = Selection & {
  characters: { id: number; name: string; server: string }[];
};

const path = "/api/preferences/gold";
const queryKey = ["gold-preferences"];
const modes = [["summed", "All summed"], ["by_group", "By group"]] as const;
const iconStyles = [
  ["standard", "Standard", "Gray icons."],
  ["soft_color", "Soft color", "Full color on the active link, hover, and keyboard focus."],
  ["color_badge", "Color badge", "A tinted square behind each icon."],
] as const;

export function Preferences() {
  const { section = "appearance" } = useSearch({ from: "/preferences" });
  const { data: session } = useSession();
  return (
    <>
      <h1>Preferences</h1>
      <nav aria-label="Preference categories" className="preference-categories">
        <Link to="/preferences" search={{ section: "appearance" }}
          activeOptions={{ exact: true, includeSearch: true }}
          aria-current={section === "appearance" ? "page" : undefined}>
          Appearance
        </Link>
        <Link to="/preferences" search={{ section: "features" }}
          activeOptions={{ exact: true, includeSearch: true }}
          aria-current={section === "features" ? "page" : undefined}>
          Features
        </Link>
      </nav>
      {section === "appearance" ? <>
        <AppearanceSettings key={session?.cache_scope} />
        <OverviewLayoutPreferences />
        <Suspense fallback={<p id="dashboard-layouts" role="status">Loading roster dashboard layouts…</p>}>
          <DashboardLayoutPreferences />
        </Suspense>
        <TourPreferences />
      </> : <>
        <GoldSettings />
        <ExpiryWarningSettings key={session?.cache_scope} />
      </>}
    </>
  );
}

function AppearanceSettings() {
  const { data: session } = useSession();
  const query = useAppearance();
  const [draft, setDraft] = useState<Appearance>();
  const save = useSaveAppearance();
  const value = draft ?? query.data;
  const readOnly = session?.user?.locked || save.isPending;
  return (
    <section className="panel" aria-labelledby="character-page-preference">
      <h2 id="character-page-preference">Navigation appearance</h2>
      <p>Applies to your account across browsers.</p>
      {query.error && <p role="alert">{query.error.message}</p>}
      {query.isPending && <p role="status">Loading appearance…</p>}
      {value && (
        <form className="stack" onSubmit={(event) => {
          event.preventDefault();
          if (draft && !readOnly && session?.csrf_token) {
            const { revision, character_page, icon_style } = draft;
            save.mutate({
              update: { revision, character_page, icon_style },
              csrf: session.csrf_token,
              scope: session.cache_scope ?? null,
            }, { onSuccess: () => setDraft(undefined) });
          }
        }}>
          <fieldset disabled={readOnly}>
            <legend>Navigation icons</legend>
            {iconStyles.map(([style, label, description]) => (
              <label key={style} className="icon-style-option" data-icon-style={style}>
                <input type="radio" name="icon-style" checked={value.icon_style === style}
                  onChange={() => setDraft({ ...value, icon_style: style })} />
                <NavigationIcon icon={Compass} tone="sky" />
                <span>
                  <strong>{label}</strong>{" "}
                  <small>{description}</small>
                </span>
              </label>
            ))}
          </fieldset>
          <fieldset disabled={readOnly}>
            <legend>Character page</legend>
            <div className="stack">
              {([
                ["full", "Full", "Show Monitor, Bot, Social and Economy groups."],
                ["simple", "Simple", "Keep common panels in view and place the rest under More."],
              ] as const).map(([style, label, description]) => (
                <label key={style}>
                  <input type="radio" name="character-page" checked={value.character_page === style}
                    onChange={() => setDraft({ ...value, character_page: style })} />{" "}
                  <strong>{label}</strong> · {description}
                </label>
              ))}
            </div>
          </fieldset>
          <div className="actions">
            <Button type="submit" disabled={!draft || readOnly}>Save appearance</Button>
            {draft && (
              <Button type="button" variant="outline" disabled={save.isPending} onClick={() => {
                setDraft(undefined);
                save.reset();
                void query.refetch();
              }}>
                Discard and reload
              </Button>
            )}
          </div>
          {save.error && <p role="alert">{save.error.message}</p>}
          {save.isSuccess && !draft && <p role="status">Appearance saved.</p>}
        </form>
      )}
    </section>
  );
}

function GoldSettings() {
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
                {goldComponents.map(([key, label, description]) => (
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
  );
}
