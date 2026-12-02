import { useRef, useState } from "react";
import { Menu } from "@base-ui/react/menu";
import { useNavigate } from "@tanstack/react-router";
import { CharacterRemovalDialog } from "./character-removal-dialog";
import { Button } from "./components/ui/button";
import { accountCopy } from "./lib/account-copy";
import type { OwnedCharacter } from "./lib/character-removal";
import { commandActionLabel } from "./lib/console-events";
import { useCopy, useLocale } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";

export function CharacterHeaderMore({ character, canDisconnect, canRemove, onReview }: {
  character: OwnedCharacter;
  canDisconnect: boolean;
  canRemove: boolean;
  onReview: (action: "disconnect" | null) => void;
}) {
  const locale = useLocale();
  const shell = useCopy(shellCopy);
  const t = useCopy(accountCopy);
  const navigate = useNavigate();
  const trigger = useRef<HTMLButtonElement>(null);
  const openingDialog = useRef(false);
  const [target, setTarget] = useState<OwnedCharacter | null>(null);

  return <>
    <Menu.Root onOpenChange={(open) => { if (open) openingDialog.current = false; }}>
      <Menu.Trigger ref={trigger} render={<Button variant="outline" />}>
        {shell("more")}
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner className="theme-positioner" align="end" sideOffset={8}>
          <Menu.Popup className="theme-menu" aria-label={shell("more")}
            finalFocus={() => !openingDialog.current}>
            <Menu.Item className="theme-menu-item" disabled={!canDisconnect} onClick={() => onReview("disconnect")}>
              {commandActionLabel("disconnect", locale)}
            </Menu.Item>
            <Menu.Item className="theme-menu-item" disabled={!canRemove} onClick={() => {
              const { id, name, server, received_at } = character;
              openingDialog.current = true;
              onReview(null);
              setTarget({ id, name, server, received_at });
            }}>
              {t("removeCharacter")}
            </Menu.Item>
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
    <CharacterRemovalDialog selection={target ? [target] : null} finalFocus={trigger}
      onDismiss={() => setTarget(null)} onRemoved={() => navigate({ to: "/", replace: true })} />
  </>;
}
