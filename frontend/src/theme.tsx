import { Menu } from "@base-ui/react/menu";
import { Check, Moon, Sun } from "lucide-react";
import { useLayoutEffect, useSyncExternalStore } from "react";
import { Button } from "./components/ui/button";
import { type Session } from "./lib/api";
import { type Appearance, type Theme, useSaveAppearance } from "./lib/appearance";
import { useCopy } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";

const media = "(prefers-color-scheme: dark)";
const choices: Theme[] = ["light", "dark", "system"];

function subscribeSystemTheme(update: () => void) {
  const query = window.matchMedia(media);
  query.addEventListener("change", update);
  return () => query.removeEventListener("change", update);
}

function systemIsDark() {
  return window.matchMedia(media).matches;
}

export function useDashboardTheme(session: Session | undefined, appearance: Appearance | undefined) {
  const save = useSaveAppearance();
  const systemDark = useSyncExternalStore(subscribeSystemTheme, systemIsDark);
  const scope = session?.cache_scope ?? null;
  const currentRequest = save.variables?.scope === scope ? save.variables?.update : undefined;
  const pending = save.isPending && !!currentRequest;
  const saved = session?.user ? appearance?.theme ?? "system" : "system";
  const theme = pending ? currentRequest?.theme ?? saved : saved;
  const dark = theme === "system" ? systemDark : theme === "dark";
  const editable = !!(appearance && session?.user && !session.user.locked && session.csrf_token && !pending);

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = theme;
    return () => { delete root.dataset.theme; };
  }, [theme]);

  function change(next: Theme) {
    if (!editable || !appearance || !session?.csrf_token || next === saved) return;
    save.mutate({ update: { revision: appearance.revision, theme: next }, csrf: session.csrf_token, scope });
  }

  return { theme, dark, change, editable, error: currentRequest ? save.error : null };
}

type Control = ReturnType<typeof useDashboardTheme>;

export function ThemeMenu({ control }: { control: Control }) {
  const copy = useCopy(shellCopy);
  return <Menu.Root>
    <Menu.Trigger render={<Button variant="outline" aria-label={`${copy("theme")}: ${copy(control.theme)}`} />}>
      {copy("theme")}
    </Menu.Trigger>
    <Menu.Portal>
      <Menu.Positioner align="end" sideOffset={6} className="theme-positioner">
        <Menu.Popup className="theme-menu" aria-label={copy("theme")}>
          <Menu.RadioGroup value={control.theme} disabled={!control.editable}
            onValueChange={(value: Theme) => control.change(value)}>
            {choices.map((theme) => (
              <Menu.RadioItem key={theme} value={theme} className="theme-menu-item" closeOnClick>
                <Menu.RadioItemIndicator keepMounted className="theme-indicator">
                  <Check aria-hidden="true" size={16} />
                </Menu.RadioItemIndicator>
                {copy(theme)}
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}

export function ThemeToggle({ control }: { control: Control }) {
  const copy = useCopy(shellCopy);
  const next = control.dark ? "light" : "dark";
  const Icon = control.dark ? Sun : Moon;
  return <Button variant="outline" disabled={!control.editable} focusableWhenDisabled onClick={() => control.change(next)}>
    <Icon aria-hidden="true" />
    {copy(next === "light" ? "switchLight" : "switchDark")}
  </Button>;
}
