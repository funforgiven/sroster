import { Menu } from "@base-ui/react/menu";
import { Check, Languages } from "lucide-react";
import { useLayoutEffect } from "react";
import { Button } from "./components/ui/button";
import type { Session } from "./lib/api";
import { type Appearance, useSaveAppearance } from "./lib/appearance";
import { type Locale, localeNames, useBrowserLocale, useCopy } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";

export function useDashboardLanguage(session: Session | undefined, appearance: Appearance | undefined) {
  const save = useSaveAppearance();
  const browser = useBrowserLocale();
  const locale = session?.user ? appearance?.locale ?? "en" : browser;
  const scope = session?.cache_scope ?? null;
  const currentSave = save.variables?.scope === scope;
  const editable = !!(appearance && session?.user && session.csrf_token && !session.user.locked
    && !(currentSave && save.isPending));

  useLayoutEffect(() => {
    const root = document.documentElement;
    const previous = root.lang;
    root.lang = locale;
    return () => { root.lang = previous; };
  }, [locale]);

  function change(next: Locale) {
    if (!editable || !appearance || !session?.csrf_token || next === locale) return;
    save.mutate({ update: { revision: appearance.revision, locale: next }, csrf: session.csrf_token, scope });
  }

  return { locale, editable, change, error: currentSave ? save.error : null };
}

export function LanguageMenu({ control }: { control: ReturnType<typeof useDashboardLanguage> }) {
  const copy = useCopy(shellCopy);
  return <Menu.Root>
    <Menu.Trigger render={<Button variant="outline" aria-label={`${copy("language")}: ${localeNames[control.locale]}`} />}>
      <Languages aria-hidden="true" />
      {copy("language")}
    </Menu.Trigger>
    <Menu.Portal>
      <Menu.Positioner align="end" sideOffset={6} className="theme-positioner">
        <Menu.Popup className="theme-menu" aria-label={copy("language")}>
          <Menu.RadioGroup value={control.locale} disabled={!control.editable}
            onValueChange={(next: Locale) => control.change(next)}>
            {(Object.keys(localeNames) as Locale[]).map((locale) => (
              <Menu.RadioItem key={locale} value={locale} className="theme-menu-item" lang={locale} closeOnClick>
                <Menu.RadioItemIndicator keepMounted className="theme-indicator">
                  <Check aria-hidden="true" size={16} />
                </Menu.RadioItemIndicator>
                {localeNames[locale]}
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}
