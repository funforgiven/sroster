import { Popover } from "@base-ui/react/popover";
import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { allowedPartyMemberActions, nextMemberList, type PartyListPermissions, type PartyMemberAction } from "./lib/party-member-lists";
import { profileFieldLabel } from "./lib/profile-field-copy";
import { partyListCopy, partyMemberActionCopy } from "./lib/social-action-copy";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, reportedSettingsRevision, useProfileSave, useSavedProfileSettings,
  type ProfileUpdate } from "./profile-settings";
import { PartyRoster } from "./social";

type Frame = ReturnType<typeof useSavedProfileSettings>["data"];
type EditableFrame = { frame: NonNullable<Frame>; keys: string[] };
type ListFrames = Record<PartyMemberAction["panel"], EditableFrame | null>;
type Candidate = {
  action: PartyMemberAction;
  profile: string;
  revision: string;
  before: string[];
  after: string[];
};

function editableFrame(character: Character, panel: PartyMemberAction["panel"], frame: Frame, permitted: boolean): EditableFrame | null {
  const keys = character[`${panel}_edit_keys`];
  if (!permitted || !character.online || !frame?.revision || frame.profile !== character.profile
    || frame.revision !== reportedSettingsRevision(panel, character) || !Array.isArray(keys)) return null;
  return { frame, keys: keys.filter((key): key is string => typeof key === "string") };
}

function candidate(action: PartyMemberAction, member: string, editable: EditableFrame | null): Candidate | null {
  if (!editable?.keys.includes(action.key)) return null;
  const { frame } = editable;
  if (frame.profile === null || frame.revision === null ||
      !frame.fields.some((field) => field.key === action.key && field.unit === action.unit)) return null;
  const before = frame.values?.[action.key];
  if (!Array.isArray(before)) return null;
  const after = nextMemberList(action, member, before);
  return after ? { action, profile: frame.profile, revision: frame.revision, before, after } : null;
}

function MemberListActions({ member, character, frames, actions, blocked, submit, close }: {
  member: string; character: Character; frames: ListFrames; actions: PartyMemberAction[];
  blocked: boolean; submit: (update: ProfileUpdate) => void; close: () => void;
}) {
  const locale = useLocale();
  const t = useCopy(partyListCopy);
  const actionLabel = useCopy(partyMemberActionCopy);
  const [review, setReview] = useState<Candidate | null>(null);
  const current = review && candidate(review.action, member, frames[review.action.panel]);
  const fresh = review && current && current.profile === review.profile && current.revision === review.revision;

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
    close();
  }

  return review ? <>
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
  </> : actions.map((action) => {
    const next = candidate(action, member, frames[action.panel]);
    return <Button key={action.id} size="sm" variant="outline" disabled={!next || blocked}
      onClick={() => setReview(next)}>{actionLabel(action.id)}</Button>;
  });
}

export function PartyRosterLists({ id, character, csrf, permissions, reportedCount }: {
  id: string; character: Character; csrf: string; permissions: PartyListPermissions; reportedCount?: number;
}) {
  const t = useCopy(partyListCopy);
  const party = useSavedProfileSettings(id, character, "party", permissions.party);
  const attack = useSavedProfileSettings(id, character, "attack", permissions.attack);
  const actions = allowedPartyMemberActions(permissions);
  const mayEdit = actions.length > 0;
  const save = useProfileSave(id, csrf, mayEdit);
  const frames = {
    party: editableFrame(character, "party", party.error ? undefined : party.data, permissions.party),
    attack: editableFrame(character, "attack", attack.error ? undefined : attack.data, permissions.attack),
  };
  return <>
    <PartyRoster character={character} reportedCount={reportedCount} memberActions={mayEdit ? (member, open, setOpen) => (
      <Popover.Root open={open} onOpenChange={setOpen}>
        <Popover.Trigger className="item-name" aria-label={t("trigger", { member })} onKeyDown={(event) => {
          if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
            event.preventDefault();
            setOpen(true);
          }
        }}>{t("lists")}</Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner className="item-card-position" side="bottom" align="end" sideOffset={6} collisionPadding={8}>
            <Popover.Popup className="item-card stack party-member-menu">
              <Popover.Title>{t("title", { member })}</Popover.Title>
              {open && <MemberListActions member={member} character={character} frames={frames} actions={actions}
                blocked={save.blocked} submit={save.submit} close={() => setOpen(false)} />}
              <Popover.Close className="item-card-close">{t("close")}</Popover.Close>
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
    ) : undefined} />
    {mayEdit && <ProfileSaveFeedback save={save} label={t("feedback")} />}
  </>;
}
