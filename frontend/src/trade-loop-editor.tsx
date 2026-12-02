import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { commerceCopy } from "./lib/commerce-copy";
import { useCopy, useLocale } from "./lib/locale";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";

type Draft = { profile: string; revision: string; count: number; order: number[] };
type Request = { action: "set_trade_options"; request_id: string;
  parameters: { profile: string; expected_revision: string; loop_order: number[] } };

export function TradeLoopEditor({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const t = useCopy(commerceCopy);
  const locale = useLocale();
  const [draft, setDraft] = useState<Draft | null>(null);
  const [review, setReview] = useState(false);
  const [submittedRevision, setSubmittedRevision] = useState<string>();
  const save = useProfileSave<Request>(id, csrf, canWrite);
  const { trade_loop: loop } = character;
  const profile = typeof character.profile === "string" ? character.profile : null;
  const available = character.trade_loop_edit === true && !!loop && profile !== null;
  const awaitingReadback = save.status === "done" && submittedRevision === loop?.revision;
  const ready = available && canWrite && Boolean(csrf) && character.online && character.trading === false && !awaitingReadback;
  const current = ready && draft && loop && draft.profile === profile && draft.count === loop.runs && draft.revision === loop.revision;
  const removed = draft ? Array.from({ length: draft.count }, (_, index) => index).filter((index) => !draft.order.includes(index)) : [];
  const changed = !!draft && (removed.length > 0 || draft.order.some((index, position) => index !== position));
  const runName = (index: number) => t("savedRun", { number: (index + 1).toLocaleString(locale) });

  useEffect(() => {
    if (save.status === "done") setDraft(null);
  }, [save.status]);

  function move(position: number, offset: number) {
    setDraft((previous) => {
      if (!previous) return previous;
      const to = position + offset;
      if (to < 0 || to >= previous.order.length) return previous;
      const order = [...previous.order];
      [order[position], order[to]] = [order[to], order[position]];
      return { ...previous, order };
    });
  }

  return <>
    <Dialog.Root open={draft !== null} onOpenChange={(open) => {
      if (open && ready && loop && profile !== null) {
        setReview(false);
        setDraft({ profile, revision: loop.revision, count: loop.runs,
          order: Array.from({ length: loop.runs }, (_, index) => index) });
      } else if (!open && !save.pending) setDraft(null);
    }}>
      {canWrite && available && <Dialog.Trigger render={<Button variant="outline" size="sm" disabled={!ready || save.blocked} />}>
        {t("editRunOrder")}
      </Dialog.Trigger>}
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack">
          <Dialog.Title>{t(review ? "reviewRunOrder" : "editRunOrder")}</Dialog.Title>
          <Dialog.Description>{t("runOrderHelp")}</Dialog.Description>
          {draft && <>
            <p>{character.name} · {character.server} · {profileLabel(draft.profile, locale)}</p>
            {!current && <p role="status">{t("runOrderChanged")}</p>}
            {draft.order.length ? <ol className="divided-list">
              {draft.order.map((index, position) => <li key={index} className="row">
                <span>{runName(index)}</span>
                {!review && <div className="actions">
                  <Button size="sm" variant="outline" disabled={!current || position === 0}
                    onClick={() => move(position, -1)}>{t("moveRunUp", { run: runName(index) })}</Button>
                  <Button size="sm" variant="outline" disabled={!current || position === draft.order.length - 1}
                    onClick={() => move(position, 1)}>{t("moveRunDown", { run: runName(index) })}</Button>
                  <Button size="sm" variant="outline" disabled={!current}
                    onClick={() => setDraft({ ...draft, order: draft.order.filter((run) => run !== index) })}>
                    {t("removeRun", { run: runName(index) })}</Button>
                </div>}
              </li>)}
            </ol> : <p>{t("noRuns")}</p>}
            {review && removed.length > 0 && <p>{t("removedRuns", { runs: new Intl.ListFormat(locale).format(removed.map(runName)) })}</p>}
            <div className="actions">
              {review ? <>
                <Button disabled={!current || !changed || save.blocked} onClick={() => {
                  if (!current || !changed) return;
                  setSubmittedRevision(draft.revision);
                  save.submit({ action: "set_trade_options", request_id: crypto.randomUUID(),
                    parameters: { profile: draft.profile, expected_revision: draft.revision, loop_order: draft.order } });
                }}>{t("saveRunOrder")}</Button>
                <Button variant="outline" disabled={save.pending} onClick={() => setReview(false)}>{t("edit")}</Button>
              </> : <Button disabled={!current || !changed || save.blocked} onClick={() => setReview(true)}>{t("reviewRunOrder")}</Button>}
              <Dialog.Close render={<Button variant="outline" disabled={save.pending} />}>{t("cancel")}</Dialog.Close>
            </div>
            <ProfileSaveFeedback save={save} label={t("saveRunOrder")} />
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
    {draft === null && <ProfileSaveFeedback save={save} label={t("saveRunOrder")} />}
  </>;
}
