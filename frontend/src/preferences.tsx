import { lazy, Suspense, useState } from "react";
import { Link, useSearch } from "@tanstack/react-router";
import { Compass } from "lucide-react";
import { NavigationIcon } from "./components/navigation-icon";
import { Button } from "./components/ui/button";
import { TourPreferences } from "./guided-tours";
import { ExpiryWarningSettings } from "./expiry-warning-settings";
import { GoldSettings } from "./gold-settings";
import { useSession } from "./lib/session";
import { useAppearance, useSaveAppearance, type Appearance } from "./lib/appearance";
import { OverviewLayoutPreferences } from "./overview-layouts";

const DashboardLayoutPreferences = lazy(() => import("./dashboard-layout").then((mod) => ({
  default: mod.DashboardLayoutPreferences,
})));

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
      <div className="page-header">
        <div>
          <h1>Preferences</h1>
          <p>Personalize navigation, dashboard layouts, gold tracking and warnings.</p>
        </div>
      </div>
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
      {section === "appearance" ? <div className="stack">
        <AppearanceSettings key={session?.cache_scope} />
        <OverviewLayoutPreferences />
        <Suspense fallback={<p id="dashboard-layouts" role="status">Loading roster dashboard layouts…</p>}>
          <DashboardLayoutPreferences />
        </Suspense>
        <TourPreferences />
      </div> : <div className="workspace-main-side">
        <GoldSettings key={session?.cache_scope} />
        <ExpiryWarningSettings key={session?.cache_scope} />
      </div>}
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
          <div className="columns">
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
          </div>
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
