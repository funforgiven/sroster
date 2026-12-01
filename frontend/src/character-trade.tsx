import { useState } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { Button, buttonVariants } from "./components/ui/button";
import { Gameplay } from "./gameplay";
import type { Character } from "./lib/api";
import { display, ItemTable, useCharacterContainers } from "./measurements";
import { profileLabel } from "./native-selection";
import { SavedProfileSettings } from "./profile-settings";
import { TradeItems } from "./trade-items";
import { RequestErrorText } from "./request-error-text";

const cargoSections = [
  ["transport", "Transport cargo"],
  ["job_pouch", "Job pouch"],
] as const;

export default function CharacterTrade({ id, character, canWrite, canOperateTrade, csrf }: {
  id: string;
  character: Character;
  canWrite: boolean;
  canOperateTrade: boolean;
  csrf: string;
}) {
  const [tab, setTab] = useState<"loop" | "items" | "options">("loop");
  const cargo = useCharacterContainers(id, tab === "loop");
  const jobType = typeof character.job_type === "string" ? character.job_type : "";
  const nickname = typeof character.job_name === "string" ? character.job_name : "";
  const level = typeof character.job_level === "number" ? character.job_level : null;
  const progress = typeof character.job_xp === "number" && typeof character.job_max_xp === "number"
    ? `${display(character.job_xp)} / ${display(character.job_max_xp)} EXP`
    : null;
  return <Tabs.Root value={tab} onValueChange={setTab} className="stack">
    <Tabs.List className="segmented inventory-tabs" aria-label="Trade views">
      <Tabs.Tab value="loop" className={buttonVariants({ variant: "outline" })}>Loop</Tabs.Tab>
      <Tabs.Tab value="items" className={buttonVariants({ variant: "outline" })}>Items</Tabs.Tab>
      <Tabs.Tab value="options" className={buttonVariants({ variant: "outline" })}>Options</Tabs.Tab>
    </Tabs.List>
    <Tabs.Panel value="loop" keepMounted><div className="stack">
    <div className={(jobType || nickname || level !== null || progress) ? "columns" : "stack"}>
      <section className="panel">
        <h2 className="card-label">Trade loop</h2>
        <dl>
          <div><dt>Auto trade</dt><dd><span className="badge" data-tone={character.trading === true ? "ok" : !character.online ? "warn" : undefined} data-dot>
            {!character.online ? "Last report is stale"
              : character.trading === true ? "Running"
              : character.trading === false ? "Stopped" : "Awaiting native state"}
          </span></dd></div>
          <div><dt>Active phBot profile</dt><dd>{typeof character.profile === "string" ? profileLabel(character.profile) : "Unavailable"}</dd></div>
        </dl>
        {canOperateTrade && <Gameplay key={id} id={id} character={character} canWrite={canOperateTrade} csrf={csrf} variant="trade" />}
      </section>
      {(jobType || nickname || level !== null || progress) ? <section className="panel">
        <h2 className="card-label">Job progress</h2>
        <dl>
          {jobType && <div><dt>Job</dt><dd>{jobType}</dd></div>}
          {nickname && <div><dt>Nickname</dt><dd>{nickname}</dd></div>}
          {level !== null && <div><dt>Level</dt><dd>{display(level)}</dd></div>}
          {progress && <div><dt>Progress</dt><dd>{progress}</dd></div>}
        </dl>
      </section> : null}
    </div>
    <section className="panel">
      <div className="actions">
        <h2>Cargo</h2>
        <Button type="button" variant="outline" disabled={cargo.isFetching} onClick={() => void cargo.refetch()}>
          {cargo.isFetching ? "Loading cargo…" : "Refresh cargo"}
        </Button>
      </div>
      {cargo.error ? <p role="alert"><RequestErrorText error={cargo.error} /></p> : cargo.isPending ? <p role="status">Loading cargo…</p>
        : cargoSections.map(([kind, title]) => {
          const sample = cargo.data?.containers[kind];
          const contents = sample?.contents;
          return <section key={kind} aria-label={title}>
            <h3>{title}</h3>
            {sample && <p>Last reported {new Date(sample.at * 1000).toLocaleString()}{contents &&
              ` · ${contents.items.length} of ${contents.size} slots occupied`}</p>}
            {!sample ? <p>Waiting for a report.</p> : !contents ? <p>Unavailable in phBot.</p>
              : contents.items.length ? <ItemTable items={contents.items} target={{ character: character.id, source: kind }} />
              : <p>Empty.</p>}
          </section>;
        })}
    </section>
    </div></Tabs.Panel>
    <Tabs.Panel value="items">
      <TradeItems id={id} character={character} csrf={csrf} canWrite={canWrite} />
    </Tabs.Panel>
    <Tabs.Panel value="options" keepMounted>
      <SavedProfileSettings id={id} character={character} canWrite={canWrite} csrf={csrf}
        panel="trade_options" section="Options" visible={tab === "options"} />
    </Tabs.Panel>
  </Tabs.Root>;
}
