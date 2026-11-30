import { Menu } from "@base-ui/react/menu";
import { Check, Moon, Sun } from "lucide-react";
import { useLayoutEffect, useSyncExternalStore } from "react";
import { Button } from "./components/ui/button";
import { type Session } from "./lib/api";
import { type Appearance, type Theme, useSaveAppearance } from "./lib/appearance";

const media = "(prefers-color-scheme: dark)";
const choices = { light: "Light", dark: "Dark", system: "System" } satisfies Record<Theme, string>;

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
  return <Menu.Root>
    <Menu.Trigger render={<Button variant="outline" aria-label={`Theme: ${choices[control.theme]}`} />}>
      Theme
    </Menu.Trigger>
    <Menu.Portal>
      <Menu.Positioner align="end" sideOffset={6} className="theme-positioner">
        <Menu.Popup className="theme-menu" aria-label="Theme">
          <Menu.RadioGroup value={control.theme} disabled={!control.editable}
            onValueChange={(value: Theme) => control.change(value)}>
            {(Object.keys(choices) as Theme[]).map((theme) => (
              <Menu.RadioItem key={theme} value={theme} className="theme-menu-item" closeOnClick>
                <Menu.RadioItemIndicator keepMounted className="theme-indicator">
                  <Check aria-hidden="true" size={16} />
                </Menu.RadioItemIndicator>
                {choices[theme]}
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}

export function ThemeFooter({ control }: { control: Control }) {
  const next = control.dark ? "light" : "dark";
  const Icon = control.dark ? Sun : Moon;
  return <footer className="site-footer">
    <Button variant="outline" disabled={!control.editable} focusableWhenDisabled onClick={() => control.change(next)}>
      <Icon aria-hidden="true" />
      Switch to {next} theme
    </Button>
  </footer>;
}
