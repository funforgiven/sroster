import { useId, useRef, useState } from "react";
import { Button } from "./components/ui/button";
import { accountCopy } from "./lib/account-copy";
import { copyFor, useLocale } from "./lib/locale";
import { useTourChange, useTours, type TourId, type TourProgress } from "./lib/tours";

type Step = readonly [heading: string, guidance: string];
const tours = {
  roster: [
    ["Bring your characters online", "Connect a PC in Installations and enter the game on its phBot. The roster fills as reports arrive."],
    ["Follow a character or a party", "Select rows to work with a group. Open a character’s name for its Overview, or use the Live panel to follow its map."],
    ["Arrange your dashboard", "Use Columns to choose measurements, and Layout to organize the panels you use on a computer or phone."],
  ],
  character: [
    ["Read the current report", "The heading shows the server, character, and last report. Overview brings together progress, activity, supplies and the live map."],
    ["Find the panel you need", "Statistics shows measurements over time. Use the character navigation for inventory, bot, social and economy panels. Preferences offers Full and Simple navigation."],
    ["Check which actions are available", "Gameplay controls depend on your access and the connected phBot. The character heading identifies read-only access."],
  ],
  world_map: [
    ["Find your party", "Choose which characters to show, then pan or zoom. Training areas and optional event layers give context to the latest positions."],
    ["Plan a route", "Pick a reporter before planning stops. Review the script and its server before saving it to your route library."],
  ],
  history: [
    ["Find an event or item drop", "Choose a view and time window, then filter by character or search for an event. Drops has separate item and equipment filters."],
    ["Compare a session or a day", "Use a history mark to start at a specific point. Gold and Summary follow your configured day boundary and gold preferences."],
  ],
  schedules: [
    ["Schedule an eligible bot action", "Choose the intended target, action, local time and days. Check the time zone and repeat days before adding the schedule."],
    ["Check what happened", "My schedules shows when each entry runs next and its recent results. Pause a schedule when it should stop sending actions."],
  ],
  notes: [
    ["Keep a private note", "Create a note or a task list. Linking a character gives it context while the note stays in your account."],
    ["Add a reminder", "Choose a time or an available character condition. Fired reminders appear in Notifications."],
  ],
  items: [
    ["Search your available stock", "Search across authorized characters and narrow results by container. Open an item to read its available details."],
    ["Check when stock was observed", "Inventory and storage may update at different times. Use the reported container timestamp when deciding whether a result is current."],
  ],
  market: [
    ["Browse published stall listings", "Choose a server, search for an item, and refine by category or price. The market lists stock owners have chosen to publish."],
    ["Check an offer’s scope", "Read the item and stall details for the selected server. A server with no open public listings can have an empty market."],
  ],
  overlay: [
    ["Choose what a stream can show", "Select characters and visible fields, then check the private preview. Hide names if they should stay out of the stream."],
    ["Manage the OBS source", "An OBS source link grants access to the selected overlay fields. Rotate the link when you want to revoke the old address."],
  ],
  layouts: [
    ["Find an arrangement for your screen", "Filter the gallery by page and by computer or phone. A preview shows the arrangement and its author."],
    ["Use or share a layout", "Using a published layout selects its arrangement for that page and device. Share your own named board from the roster or Overview Layout menu."],
  ],
  alerts: [
    ["Pick the events that matter", "Enable the alerts you want to receive and check the recent alert list for reports from your characters."],
    ["Choose a delivery channel", "Set up browser push or Discord separately. Quiet hours control when external messages are sent."],
  ],
  notifications: [
    ["Review fired reminders", "See which note fired and when it happened. Use Mark read when you’ve handled an entry."],
  ],
  installations: [
    ["Connect a phBot PC", "Create a named installation and save its credential in the Sroster publisher on that PC. Sign into the game and look for a fresh roster report."],
    ["Choose which characters can join", "Use the admission options to review characters before they appear in your roster."],
    ["Manage credentials and chat", "Rotate or revoke an installation credential from its row. Chat key setup is a separate opt-in under Chat keys."],
  ],
  sharing: [
    ["Choose who can see or operate characters", "Use a provisioned friend’s code, select a character or account scope, and choose read or gameplay access before sending the grant."],
    ["Review and revoke access", "Review incoming and granted access on this page. Manage anonymous read-only links separately on the owned character’s Sharing panel."],
  ],
} satisfies Record<Exclude<TourId, "account">, readonly Step[]>;

export function PageTour({ tour }: { tour: TourId }) {
  const context = useTours();
  const { enabled, key, progress } = context;
  if (!enabled || !progress.isSuccess || !progress.isFetchedAfterMount) return null;
  return <TourVisit key={`${key[1]}:${tour}`} tour={tour} progress={progress.data} context={context} />;
}

function TourVisit({ tour, progress, context }: {
  tour: TourId;
  progress: TourProgress;
  context: ReturnType<typeof useTours>;
}) {
  const locale = useLocale(tour === "account" ? undefined : "en");
  const t = copyFor(accountCopy, locale);
  const [generation] = useState(progress.generation);
  const [index, setIndex] = useState(0);
  const heading = useId();
  const section = useRef<HTMLElement>(null);
  const stepTitle = useRef<HTMLHeadingElement>(null);
  const change = useTourChange(context.key, context.csrf, () => {
    const panel = section.current;
    if (panel && (document.activeElement === document.body || panel.contains(document.activeElement))) {
      panel.closest("main")?.focus({ preventScroll: true });
    }
  });
  if (generation !== progress.generation || progress.completed.includes(tour)) return null;
  const steps = tour === "account" ? [
    [t("guideProfile"), t("guideProfileHelp")],
    [t("guideExport"), t("guideExportHelp")],
  ] : tours[tour];
  const [title, guidance] = steps[index];
  const last = index === steps.length - 1;
  const step = t("guideStep", {
    current: (index + 1).toLocaleString(locale), total: steps.length.toLocaleString(locale),
  });
  const finish = () => change.mutate({ operation: "complete", generation, tour });
  return <section className="panel guided-tour" ref={section} aria-labelledby={heading} lang={locale}>
    <div aria-live="polite">
      <p className="eyebrow">{t("pageGuide")}{steps.length > 1 && ` · ${step}`}</p>
      <h2 id={heading} ref={stepTitle} tabIndex={-1}>{title}</h2>
      <p>{guidance}</p>
    </div>
    <div className="actions">
      {index > 0 && <Button type="button" variant="outline" disabled={change.isPending}
        onClick={() => {
          if (index === 1) stepTitle.current?.focus({ preventScroll: true });
          setIndex((step) => Math.max(0, step - 1));
        }}>{t("previous")}</Button>}
      <Button type="button" disabled={change.isPending}
        onClick={last ? finish : () => setIndex((step) => Math.min(step + 1, steps.length - 1))}>
        {t(last ? "done" : "next")}
      </Button>
      {!last && <Button type="button" variant="ghost" disabled={change.isPending} onClick={finish}>
        {t("skipTour")}
      </Button>}
    </div>
    {change.error && <p role="alert" lang="en">{change.error.message}</p>}
  </section>;
}

export function TourPreferences() {
  const { progress, enabled, key, csrf } = useTours();
  const change = useTourChange(key, csrf);
  const generation = progress.data?.generation;
  return <section className="panel" aria-labelledby="guided-tour-preferences">
    <h2 id="guided-tour-preferences">Guided tours</h2>
    <p>Guides explain a page’s controls on your first visit. Reset them to see them again.</p>
    <Button type="button" variant="outline" disabled={!enabled || generation === undefined || change.isPending}
      onClick={() => {
        if (generation !== undefined) change.mutate({ operation: "reset", generation });
      }}>
      Show the tours again
    </Button>
    {change.isSuccess && <p role="status">Tours will appear when you revisit their pages.</p>}
    {change.error && <p role="alert">{change.error.message}</p>}
    {enabled && progress.error && <p role="alert">{progress.error.message}</p>}
  </section>;
}
