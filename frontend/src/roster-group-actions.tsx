import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { Link } from "@tanstack/react-router";
import { lazy, Suspense, useRef, useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { commandActionCopy } from "./lib/console-copy";
import { useCopy } from "./lib/locale";
import { groupActionEnabled, groupActions, groupReviewScope, type GroupAction } from "./lib/roster-group-actions";
import { rosterTableCopy } from "./lib/roster-table-copy";
import { useSession } from "./lib/session";
import { GrantForm } from "./management";

const RosterCommands = lazy(() => import("./roster-commands").then((module) => ({ default: module.RosterCommands })));
const MarkButton = lazy(() => import("./history-mark"));
type ReviewAction = Exclude<GroupAction, "pick">;

export function RosterGroupActions({ id, name, count, members, csrf, pick }: {
  id: string;
  name: string;
  count: number;
  members: Character[];
  csrf: string;
  pick: () => void;
}) {
  const t = useCopy(rosterTableCopy);
  const actionText = useCopy(commandActionCopy);
  const session = useSession(false);
  const writable = !!csrf && session.data?.user?.locked !== true;
  const trigger = useRef<HTMLButtonElement>(null);
  const openingDialog = useRef(false);
  const [review, setReview] = useState<{ action: ReviewAction; scope: string } | null>(null);
  const scope = groupReviewScope(members, count);
  const action = review?.scope === scope && writable ? review.action : null;
  if (review && action === null) setReview(null);
  const close = () => setReview(null);
  const labels: Record<GroupAction, string> = {
    return_to_town: t("returnGroup"), set_profile: actionText("set_profile"),
    set_training_area: actionText("set_training_area"), disconnect: t("disconnectGroup"),
    mark: t("markGroup"), share: t("shareGroup"), pick: t("pickGroupActions"),
  };

  return <>
    <Menu.Root onOpenChange={(open) => { if (open) openingDialog.current = false; }}>
      <Menu.Trigger ref={trigger} render={<Button variant="outline" size="sm" aria-label={t("groupActionsFor", { name })} />}>
        {t("groupActions")}
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner className="theme-positioner" align="end" sideOffset={8}>
          <Menu.Popup className="theme-menu" aria-label={t("groupActionsFor", { name })}
            finalFocus={() => !openingDialog.current}>
            {groupActions.map((choice) => <Menu.Item key={choice} className="theme-menu-item"
              disabled={!groupActionEnabled(choice, members, count, writable)} onClick={() => {
                if (choice === "pick") {
                  pick();
                  return;
                }
                openingDialog.current = true;
                setReview({ action: choice, scope });
              }}>{labels[choice]}</Menu.Item>)}
            <Menu.LinkItem render={<Link to="/alerts" hash={`group-${id}`} />} closeOnClick
              className="theme-menu-item" aria-label={t("alertsFor", { name })}>{t("alerts")}</Menu.LinkItem>
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>

    <Dialog.Root open={action !== null} onOpenChange={(open) => { if (!open) close(); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack" finalFocus={trigger}>
          {action !== null && <>
            <div className="row">
              <Dialog.Title>{t("groupActionTitle", { action: labels[action], name })}</Dialog.Title>
              <Dialog.Close render={<Button variant="outline" size="sm" />}>{t("closeGroupReview")}</Dialog.Close>
            </div>
            {action !== "share" && <ul aria-label={t("characters")}>
              {members.map((member) => <li key={member.id}>{member.name} · {member.server}</li>)}
            </ul>}
            {action === "share" ? <GrantForm scope="character" targets={members} csrf={csrf} fromRoster />
              : <Suspense fallback={null}>
                {action === "mark" ? <MarkButton characters={members.map((member) => member.id)} csrf={csrf} initialOpen onCancel={close} />
                  : <RosterCommands members={members} csrf={csrf} groupCommand={action} closeReview={close} />}
              </Suspense>}
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </>;
}
