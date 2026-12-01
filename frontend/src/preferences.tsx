import { lazy, Suspense, useState } from "react";
import { Link, useSearch } from "@tanstack/react-router";
import { Compass } from "lucide-react";
import { NavigationIcon } from "./components/navigation-icon";
import { Button } from "./components/ui/button";
import { ExpiryWarningSettings } from "./expiry-warning-settings";
import { GoldSettings } from "./gold-settings";
import { useSession } from "./lib/session";
import { useAppearance, useSaveAppearance, type Appearance } from "./lib/appearance";
import { useCopy } from "./lib/locale";
import { preferenceCopy } from "./lib/preference-copy";
import { shellCopy } from "./lib/shell-copy";
import { OverviewLayoutPreferences } from "./overview-layouts";
import { RequestErrorText } from "./request-error-text";

const DashboardLayoutPreferences = lazy(() => import("./dashboard-layout").then((mod) => ({
  default: mod.DashboardLayoutPreferences,
})));

const iconStyles = [
  ["standard", "standard", "standardHelp"],
  ["soft_color", "softColor", "softColorHelp"],
  ["color_badge", "colorBadge", "colorBadgeHelp"],
] as const;

export function Preferences() {
  const t = useCopy(preferenceCopy);
  const shell = useCopy(shellCopy);
  const { section = "appearance" } = useSearch({ from: "/preferences" });
  const { data: session } = useSession();
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{shell("preferences")}</h1>
          <p>{t("subtitle")}</p>
        </div>
      </div>
      <nav aria-label={t("categories")} className="preference-categories">
        <Link to="/preferences" search={{ section: "appearance" }}
          activeOptions={{ exact: true, includeSearch: true }}
          aria-current={section === "appearance" ? "page" : undefined}>
          {t("appearance")}
        </Link>
        <Link to="/preferences" search={{ section: "features" }}
          activeOptions={{ exact: true, includeSearch: true }}
          aria-current={section === "features" ? "page" : undefined}>
          {t("features")}
        </Link>
      </nav>
      {section === "appearance" ? <div className="stack">
        <AppearanceSettings key={session?.cache_scope} />
        <OverviewLayoutPreferences />
        <Suspense fallback={<p id="dashboard-layouts" role="status">{t("loadingLayouts")}</p>}>
          <DashboardLayoutPreferences />
        </Suspense>
      </div> : <div className="workspace-main-side">
        <GoldSettings key={session?.cache_scope} />
        <ExpiryWarningSettings key={session?.cache_scope} />
      </div>}
    </>
  );
}

function AppearanceSettings() {
  const t = useCopy(preferenceCopy);
  const { data: session } = useSession();
  const query = useAppearance();
  const [draft, setDraft] = useState<Appearance>();
  const save = useSaveAppearance();
  const value = draft ?? query.data;
  const readOnly = session?.user?.locked || save.isPending;
  return (
    <section className="panel" aria-labelledby="character-page-preference">
      <h2 id="character-page-preference">{t("navigationAppearance")}</h2>
      <p>{t("accountScope")}</p>
      {query.error && <p role="alert"><RequestErrorText error={query.error} /></p>}
      {query.isPending && <p role="status">{t("loadingAppearance")}</p>}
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
              <legend>{t("icons")}</legend>
              {iconStyles.map(([style, label, description]) => (
                <label key={style} className="icon-style-option" data-icon-style={style}>
                  <input type="radio" name="icon-style" checked={value.icon_style === style}
                    onChange={() => setDraft({ ...value, icon_style: style })} />
                  <NavigationIcon icon={Compass} tone="sky" />
                  <span>
                    <strong>{t(label)}</strong>{" "}
                    <small>{t(description)}</small>
                  </span>
                </label>
              ))}
            </fieldset>
            <fieldset disabled={readOnly}>
              <legend>{t("characterPage")}</legend>
              <div className="stack">
                {([
                  ["full", "fullHelp"],
                  ["simple", "simpleHelp"],
                ] as const).map(([style, description]) => (
                  <label key={style}>
                    <input type="radio" name="character-page" checked={value.character_page === style}
                      onChange={() => setDraft({ ...value, character_page: style })} />{" "}
                    <strong>{t(style)}</strong> · {t(description)}
                  </label>
                ))}
              </div>
            </fieldset>
          </div>
          <div className="actions">
            <Button type="submit" disabled={!draft || readOnly}>{t("save")}</Button>
            {draft && (
              <Button type="button" variant="outline" disabled={save.isPending} onClick={() => {
                setDraft(undefined);
                save.reset();
                void query.refetch();
              }}>
                {t("reload")}
              </Button>
            )}
          </div>
          {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
          {save.isSuccess && !draft && <p role="status">{t("saved")}</p>}
        </form>
      )}
    </section>
  );
}
