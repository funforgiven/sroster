import { Dialog } from "@base-ui/react/dialog";
import { Tabs } from "@base-ui/react/tabs";
import { useRef } from "react";
import { Button, buttonVariants } from "./components/ui/button";
import { Gameplay } from "./gameplay";
import { readableQueryData, type Character, type TradeTransportChoice } from "./lib/api";
import { display, ItemTable, useCharacterContainers } from "./measurements";
import { profileLabel } from "./native-selection";
import { commerceCopy } from "./lib/commerce-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useCharacterTab } from "./lib/use-character-tab";
import { SavedProfileSettings } from "./profile-settings";
import { TradeItems } from "./trade-items";
import { TradeLoopEditor } from "./trade-loop-editor";
import { RequestErrorText } from "./request-error-text";

const cargoSections = ["transport", "job_pouch"] as const;

function TradeTransports({ choices }: { choices: TradeTransportChoice[] | undefined }) {
  const t = useCopy(commerceCopy);
  const locale = useLocale();
  const title = useRef<HTMLHeadingElement>(null);
  return <Dialog.Root>
    <Dialog.Trigger render={<Button variant="outline" size="sm" />}>{t("tradeTransports")}</Dialog.Trigger>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack" initialFocus={title}>
        <Dialog.Title ref={title} tabIndex={-1}>{t("tradeTransports")}</Dialog.Title>
        {choices === undefined ? <p>{t("tradeTransportsUnavailable")}</p> : choices.length ? (
          <div className="table-scroll"><table>
            <thead><tr><th scope="col">{t("name")}</th><th scope="col">{t("itemId")}</th></tr></thead>
            <tbody>{choices.map(({ model, name }) => <tr key={model}>
              <th scope="row">{name}</th><td>{model.toLocaleString(locale, { useGrouping: false })}</td>
            </tr>)}</tbody>
          </table></div>
        ) : <p>{t("noTradeTransports")}</p>}
        <div className="actions"><Dialog.Close render={<Button variant="outline" />}>{t("close")}</Dialog.Close></div>
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}

export default function CharacterTrade({ id, character, canWrite, canOperateTrade, csrf }: {
  id: string;
  character: Character;
  canWrite: boolean;
  canOperateTrade: boolean;
  csrf: string;
}) {
  const t = useCopy(commerceCopy);
  const locale = useLocale();
  const [tab, setTab] = useCharacterTab(id, "trade");
  const cargo = useCharacterContainers(id, tab === "loop");
  const containers = readableQueryData(cargo)?.containers;
  const jobType = typeof character.job_type === "string" ? character.job_type : "";
  const nickname = typeof character.job_name === "string" ? character.job_name : "";
  const level = typeof character.job_level === "number" ? character.job_level : null;
  const progress = typeof character.job_xp === "number" && typeof character.job_max_xp === "number"
    ? t("experience", { value: `${display(character.job_xp, locale)} / ${display(character.job_max_xp, locale)}` })
    : null;
  return <Tabs.Root value={tab} onValueChange={setTab} className="stack">
    <Tabs.List className="segmented inventory-tabs" aria-label={t("tradeViews")}>
      <Tabs.Tab value="loop" className={buttonVariants({ variant: "ghost" })}>{t("loop")}</Tabs.Tab>
      <Tabs.Tab value="items" className={buttonVariants({ variant: "ghost" })}>{t("items")}</Tabs.Tab>
      <Tabs.Tab value="options" className={buttonVariants({ variant: "ghost" })}>{t("options")}</Tabs.Tab>
    </Tabs.List>
    <Tabs.Panel value="loop" keepMounted><div className="stack">
    <div className={(jobType || nickname || level !== null || progress) ? "columns" : "stack"}>
      <section className="panel">
        <h2 className="card-label">{t("tradeLoop")}</h2>
        <dl>
          <div><dt>{t("autoTrade")}</dt><dd><span className="badge" data-tone={character.trading === true ? "ok" : !character.online ? "warn" : undefined} data-dot>
            {t(!character.online ? "stale" : character.trading === true ? "running" : character.trading === false ? "stopped" : "waitingState")}
          </span></dd></div>
          <div><dt>{t("profile")}</dt><dd>{typeof character.profile === "string" ? profileLabel(character.profile, locale) : t("unavailable")}</dd></div>
          <div><dt>{t("savedRuns")}</dt><dd>{character.trade_loop?.runs.toLocaleString(locale) ?? t("unavailable")}</dd></div>
        </dl>
        {canOperateTrade && <Gameplay key={id} id={id} character={character} canWrite={canOperateTrade} csrf={csrf} variant="trade" />}
        {tab === "loop" && <div className="actions">
          <TradeLoopEditor id={id} character={character} csrf={csrf} canWrite={canWrite} />
          <TradeTransports choices={character.trade_transport_choices} />
        </div>}
      </section>
      {(jobType || nickname || level !== null || progress) ? <section className="panel">
        <h2 className="card-label">{t("jobProgress")}</h2>
        <dl>
          {jobType && <div><dt>{t("job")}</dt><dd>{jobType}</dd></div>}
          {nickname && <div><dt>{t("nickname")}</dt><dd>{nickname}</dd></div>}
          {level !== null && <div><dt>{t("level")}</dt><dd>{display(level, locale)}</dd></div>}
          {progress && <div><dt>{t("progress")}</dt><dd>{progress}</dd></div>}
        </dl>
      </section> : null}
    </div>
    <section className="panel">
      <div className="row">
        <h2>{t("cargo")}</h2>
        <Button type="button" variant="outline" disabled={cargo.isFetching} onClick={() => void cargo.refetch()}>
          {t(!containers && cargo.isFetching ? "loadingCargo" : "refreshCargo")}
        </Button>
      </div>
      {!containers && cargo.error ? <p role="alert"><RequestErrorText error={cargo.error} /></p> : cargo.isPending ? <p role="status">{t("loadingCargo")}</p>
        : cargoSections.map((kind) => {
          const title = t(kind);
          const sample = containers?.[kind];
          const contents = sample?.contents;
          return <section key={kind} aria-label={title}>
            <h3>{title}</h3>
            {sample && <p>{t("lastReported", { time: new Date(sample.at * 1000).toLocaleString(locale) })}{contents && <> · {t("slots", {
              used: contents.items.length.toLocaleString(locale), total: display(contents.size, locale),
            })}</>}</p>}
            {!sample ? <p>{t("waitingReport")}</p> : !contents ? <p>{t("noContainer")}</p>
              : contents.items.length ? <ItemTable items={contents.items} target={{ character: character.id, source: kind }} />
              : <p>{t("emptyContainer")}</p>}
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
