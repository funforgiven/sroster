import { Tabs } from "@base-ui/react/tabs";
import { useEffect, useRef, type ReactNode } from "react";
import { buttonVariants } from "./components/ui/button";
import type { Character } from "./lib/api";
import { consoleCopy } from "./lib/console-copy";
import { copyFor, useLocale } from "./lib/locale";

export function ConsoleReporters({ members, reporter, onReporter, children }: {
  members: Character[];
  reporter: string;
  onReporter: (reporter: string) => void;
  children: ReactNode;
}) {
  const locale = useLocale();
  const t = copyFor(consoleCopy, locale);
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
  }, [locale, reporter]);
  const options = [
    { value: "", name: t("allCharacters") },
    ...members.map((member) => ({ value: String(member.id), name: `${member.server} · ${member.name}` })),
  ];
  return <Tabs.Root className="console-scope" value={reporter} onValueChange={(value) => {
    if (typeof value === "string") onReporter(value);
  }}>
    <Tabs.List ref={tabs} className="console-reporter-tabs" aria-label={t("character")}>
      {options.map(({ value, name }) => <Tabs.Tab key={value} value={value}
        className={buttonVariants({ variant: value === reporter ? "default" : "outline", size: "lg" })}>
        {name}
      </Tabs.Tab>)}
    </Tabs.List>
    <Tabs.Panel value={reporter}>{children}</Tabs.Panel>
  </Tabs.Root>;
}
