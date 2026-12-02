import { Popover } from "@base-ui/react/popover";
import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { nextMemberList, partyMemberActions, type PartyMemberAction } from "./lib/party-member-lists";
import { profileFieldLabel } from "./lib/profile-field-copy";
import { partyListCopy, partyMemberActionCopy } from "./lib/social-action-copy";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, reportedSettingsRevision, useProfileSave, useSavedProfileSettings,
  type ProfileUpdate } from "./profile-settings";
import { PartyRoster } from "./social";

type Frame = ReturnType<typeof useSavedProfileSettings>["data"];
type Candidate = {
  action: PartyMemberAction;
  profile: string;
  revision: string;
  before: string[];
  after: string[];
};

function candidate(action: PartyMemberAction, member: string, frame: Frame): Candidate | null {
  if (!frame || frame.profile === null || frame.revision === null ||
      !frame.fields.some((field) => field.key === action.key && field.unit === action.unit)) return null;
  const before = frame.values?.[action.key];
  if (!Array.isArray(before)) return null;
  const after = nextMemberList(action, member, before);
  return after ? { action, profile: frame.profile, revision: frame.revision, before, after } : null;
}

function MemberListMenu({ member, character, frames, blocked, submit }: {
  member: string; character: Character; frames: Record<PartyMemberAction["panel"], Frame>;
  blocked: boolean; submit: (update: ProfileUpdate) => void;
}) {
  const locale = useLocale();
  const t = useCopy(partyListCopy);
  const actionLabel = useCopy(partyMemberActionCopy);
  const [open, setOpen] = useState(false);
  const [review, setReview] = useState<Candidate | null>(null);
  const reviewedFrame = review && frames[review.action.panel];
  const fresh = reviewedFrame && review && reviewedFrame.profile === review.profile
    && reviewedFrame.revision === review.revision;

  function confirm() {
    if (!review || !fresh || blocked) return;
    submit({
      action: `set_${review.action.panel}`,
      request_id: crypto.randomUUID(),
      parameters: {
        profile: review.profile,
        expected_revision: review.revision,
        changes: { [review.action.key]: review.after },
      },
    });
    setReview(null);
    setOpen(false);
  }

  return <Popover.Root open={open} onOpenChange={(next) => {
    setOpen(next);
    if (!next) setReview(null);
  }}>
    <Popover.Trigger className="item-name" aria-label={t("trigger", { member })}>{t("lists")}</Popover.Trigger>
    <Popover.Portal>
      <Popover.Positioner className="item-card-position" side="bottom" align="end" sideOffset={6} collisionPadding={8}>
        <Popover.Popup className="item-card stack party-member-menu">
          <Popover.Title>{t("title", { member })}</Popover.Title>
          {review ? <>
            <p>{t("review", { action: actionLabel(review.action.id), profile: profileLabel(review.profile, locale),
              character: character.name, server: character.server })}</p>
            <dl>
              <div><dt>{t("before", { list: profileFieldLabel(review.action.list, locale) })}</dt>
                <dd>{review.before.join(", ") || t("empty")}</dd></div>
              <div><dt>{t("after")}</dt><dd>{review.after.join(", ") || t("empty")}</dd></div>
            </dl>
            {!fresh && <p role="status">{t("changed")}</p>}
            <div className="actions">
              <Button size="sm" disabled={blocked || !fresh} onClick={confirm}>{t("confirm")}</Button>
              <Button size="sm" variant="outline" onClick={() => setReview(null)}>{t("back")}</Button>
            </div>
          </> : partyMemberActions.map((action) => {
            const next = candidate(action, member, frames[action.panel]);
            return <Button key={action.id} size="sm" variant="outline" disabled={!next || blocked}
              onClick={() => setReview(next)}>{actionLabel(action.id)}</Button>;
          })}
          <Popover.Close className="item-card-close">{t("close")}</Popover.Close>
        </Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

export function PartyRosterLists({ id, character, csrf, canWrite, reportedCount }: {
  id: string; character: Character; csrf: string; canWrite: boolean; reportedCount?: number;
}) {
  const t = useCopy(partyListCopy);
  const party = useSavedProfileSettings(id, character, "party", canWrite);
  const attack = useSavedProfileSettings(id, character, "attack", canWrite);
  const save = useProfileSave(id, csrf, canWrite);
  const frames = { party: party.error ? undefined : party.data, attack: attack.error ? undefined : attack.data };
  for (const panel of ["party", "attack"] as const) {
    const frame = frames[panel];
    if (!canWrite || !character.online || !frame?.revision || frame.profile !== character.profile
      || frame.revision !== reportedSettingsRevision(panel, character)) frames[panel] = undefined;
  }
  return <>
    <PartyRoster character={character} reportedCount={reportedCount} memberActions={canWrite ? (member) => (
      <MemberListMenu member={member} character={character} frames={frames} blocked={save.blocked} submit={save.submit} />
    ) : undefined} />
    {canWrite && <ProfileSaveFeedback save={save} label={t("feedback")} />}
  </>;
}
