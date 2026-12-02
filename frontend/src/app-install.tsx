import { Dialog } from "@base-ui/react/dialog";
import { Download } from "lucide-react";
import { useRef, useState, useSyncExternalStore } from "react";
import { Button } from "./components/ui/button";
import { createInstallOffer, installAction, isInstallPage } from "./lib/app-install";
import { appInstallCopy } from "./lib/app-install-copy";
import { useCopy } from "./lib/locale";

const device = navigator as Navigator & { install?: () => Promise<unknown>; standalone?: boolean };
const standalone = window.matchMedia("(display-mode: standalone)");
const isStandalone = () => standalone.matches || device.standalone === true;
const topLevel = window.isSecureContext && window.self === window.top;
const appleMobile = /iPhone|iPad|iPod/.test(device.userAgent) ||
  (/Macintosh/.test(device.userAgent) && device.maxTouchPoints > 1);
const browserInstall = typeof device.install === "function" ? device.install.bind(device) : undefined;

// The browser can offer installation before React has mounted the header.
const offer = createInstallOffer(window,
  () => topLevel && !isStandalone() && isInstallPage(location.pathname), browserInstall);

function watchStandalone(update: () => void) {
  standalone.addEventListener("change", update);
  return () => standalone.removeEventListener("change", update);
}

export function InstallApp({ pathname }: { pathname: string }) {
  const t = useCopy(appInstallCopy);
  const snapshot = useSyncExternalStore(offer.subscribe, offer.getSnapshot);
  const standaloneMode = useSyncExternalStore(watchStandalone, isStandalone);
  const [help, setHelp] = useState<{ method: "apple" | "browser"; open: boolean }>({ method: "browser", open: false });
  const trigger = useRef<HTMLButtonElement>(null);
  if (!topLevel || standaloneMode || !isInstallPage(pathname)) return null;

  const { installing, result } = snapshot;
  const action = installAction(snapshot, appleMobile);
  const label = t(action === "prompt" ? "install" : "help");
  const open = help.open && result !== "ready";
  const status = installing ? "installing" : result;
  return (
    <div className="app-install">
      {action && (
        <Button ref={trigger} variant="ghost" className="dashboard-tool" aria-label={label} title={label}
          aria-haspopup={action === "prompt" ? undefined : "dialog"} aria-disabled={installing}
          onClick={() => {
            if (action === "prompt") void offer.request();
            else setHelp({ method: action, open: true });
          }}>
          <Download aria-hidden="true" />
        </Button>
      )}
      <Dialog.Root open={open} onOpenChange={(next) => setHelp((previous) => ({ ...previous, open: next }))}>
        <Dialog.Portal>
          <Dialog.Backdrop className="pin-backdrop" />
          <Dialog.Popup className="panel pin-dialog stack" finalFocus={trigger}>
            <Dialog.Title>{t("install")}</Dialog.Title>
            <Dialog.Description>{t(help.method)}</Dialog.Description>
            <div className="actions">
              <Dialog.Close render={<Button variant="outline" />}>{t("close")}</Dialog.Close>
            </div>
          </Dialog.Popup>
        </Dialog.Portal>
      </Dialog.Root>
      <span className="sr-only" role="status">{status && t(status)}</span>
    </div>
  );
}
