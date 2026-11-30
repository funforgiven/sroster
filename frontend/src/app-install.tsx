import { Dialog } from "@base-ui/react/dialog";
import { Download } from "lucide-react";
import { useSyncExternalStore } from "react";
import { Button } from "./components/ui/button";
import { createInstallOffer, isInstallPage } from "./lib/app-install";
import { useCopy, type Translation } from "./lib/locale";

const copy = {
  install: ["Install Sroster", "Sroster’ı yükle", "Sroster installieren", "Instalar Sroster", "Instalar Sroster"],
  instructions: [
    "In Safari, open Sroster’s home page and tap Share, then Add to Home Screen. Turn on Open as Web App if shown, then tap Add.",
    "Safari’de Sroster’ın ana sayfasını açıp Paylaş’a, ardından Ana Ekrana Ekle’ye dokunun. Varsa Web Uygulaması Olarak Aç’ı etkinleştirip Ekle’ye dokunun.",
    "Öffne die Sroster-Startseite in Safari. Tippe auf Teilen und dann auf Zum Home-Bildschirm. Aktiviere, falls angeboten, Als Web-App öffnen und tippe auf Hinzufügen.",
    "Abre la página de inicio de Sroster en Safari. Toca Compartir y luego Añadir a pantalla de inicio. Si aparece Abrir como app web, actívalo y toca Añadir.",
    "Abra a página inicial do Sroster no Safari. Toque em Compartilhar e depois em Adicionar à Tela de Início. Se aparecer Abrir como App da Web, ative a opção e toque em Adicionar.",
  ],
  close: ["Close", "Kapat", "Schließen", "Cerrar", "Fechar"],
  installing: ["Waiting for the browser", "Tarayıcı bekleniyor", "Warte auf den Browser", "Esperando al navegador", "Aguardando o navegador"],
  ready: ["Look for Sroster in your apps", "Uygulamalarınızda Sroster’ı arayın", "Suche Sroster in deinen Apps", "Busca Sroster entre tus aplicaciones", "Procure o Sroster entre seus aplicativos"],
  canceled: ["Installation did not finish", "Yükleme tamamlanmadı", "Installation wurde nicht abgeschlossen", "La instalación no se completó", "A instalação não foi concluída"],
  failed: ["Your browser could not start installation", "Tarayıcınız yüklemeyi başlatamadı", "Dein Browser konnte die Installation nicht starten", "Tu navegador no pudo iniciar la instalación", "Seu navegador não conseguiu iniciar a instalação"],
} satisfies Record<string, Translation>;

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
  const t = useCopy(copy);
  const { available, installing, result } = useSyncExternalStore(offer.subscribe, offer.getSnapshot);
  const standaloneMode = useSyncExternalStore(watchStandalone, isStandalone);
  if (!topLevel || standaloneMode || !isInstallPage(pathname)) return null;

  const label = t("install");
  const icon = <Download aria-hidden="true" />;
  const canPrompt = result !== "ready" && (available || installing);
  const showAppleHelp = result !== "ready" && !canPrompt && appleMobile;
  const status = installing ? "installing" : result;
  return (
    <div className="app-install">
      {canPrompt && (
        <Button variant="ghost" className="dashboard-tool" aria-label={label} title={label}
          aria-disabled={installing} onClick={() => { void offer.request(); }}>
          {icon}
        </Button>
      )}
      {showAppleHelp && (
        <Dialog.Root>
          <Dialog.Trigger render={<Button variant="ghost" className="dashboard-tool" aria-label={label} title={label} />}>
            {icon}
          </Dialog.Trigger>
          <Dialog.Portal>
            <Dialog.Backdrop className="pin-backdrop" />
            <Dialog.Popup className="panel pin-dialog">
              <Dialog.Title>{label}</Dialog.Title>
              <Dialog.Description>{t("instructions")}</Dialog.Description>
              <Dialog.Close render={<Button variant="outline" />}>{t("close")}</Dialog.Close>
            </Dialog.Popup>
          </Dialog.Portal>
        </Dialog.Root>
      )}
      <span className="sr-only" role="status">{status && t(status)}</span>
    </div>
  );
}
