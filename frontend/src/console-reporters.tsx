import { Tabs } from "@base-ui/react/tabs";
import { useEffect, useRef, type ReactNode } from "react";
import { buttonVariants } from "./components/ui/button";
import type { Character } from "./lib/api";
import { consoleCopy } from "./lib/console-copy";
import { copyFor, useLocale } from "./lib/locale";
import { useCharacterSections } from "./lib/roster-organization";
import { rosterTableCopy } from "./lib/roster-table-copy";

export function ConsoleReporters({ members, reporter, onReporter, children }: {
  members: Character[];
  reporter: string;
  onReporter: (reporter: string) => void;
  children: ReactNode;
}) {
  const locale = useLocale();
  const t = copyFor(consoleCopy, locale);
  const rosterText = copyFor(rosterTableCopy, locale);
  const sections = useCharacterSections(members);
  const layout = JSON.stringify(sections.map(({ group, members }) => [group?.name, members.map(({ id }) => id)]));
  const tabs = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const strip = tabs.current;
    const active = strip?.querySelector('[aria-selected="true"]');
    if (!strip || !active || strip.scrollWidth <= strip.clientWidth) return;
    const stripBounds = strip.getBoundingClientRect();
    const tabBounds = active.getBoundingClientRect();
    if (tabBounds.left < stripBounds.left) {
      strip.scrollLeft += tabBounds.left - stripBounds.left;
    } else if (tabBounds.right > stripBounds.right) {
      strip.scrollLeft += tabBounds.right - stripBounds.right;
    }
  }, [layout, locale, reporter]);
  function tab(value: string, name: string) {
    return <Tabs.Tab key={value} value={value}
      className={buttonVariants({ variant: value === reporter ? "default" : "outline", size: "lg" })}>
      {name}
    </Tabs.Tab>;
  }
  return <Tabs.Root className="console-scope" value={reporter} onValueChange={(value) => {
    if (typeof value === "string") onReporter(value);
  }}>
    <Tabs.List ref={tabs} className="console-reporter-tabs" aria-label={t("character")}>
      {tab("", t("allCharacters"))}
      {sections.map(({ group, members }) => {
        const label = group?.name ?? (sections.length > 1 ? rosterText("ungrouped") : undefined);
        return <div key={group?.id ?? "ungrouped"} className="console-reporter-group" role={label ? "group" : undefined} aria-label={label}>
          {label && <span className="character-group-label" aria-hidden="true">{label}</span>}
          {members.map(({ id, server, name }) => tab(String(id), `${server} · ${name}`))}
        </div>;
      })}
    </Tabs.List>
    <Tabs.Panel value={reporter}>{children}</Tabs.Panel>
  </Tabs.Root>;
}
