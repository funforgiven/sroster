import type { Translation } from "./locale.ts";

export const appInstallCopy = {
  install: ["Install Sroster", "Sroster’ı yükle", "Sroster installieren", "Instalar Sroster", "Instalar Sroster"],
  help: ["Installation help", "Yükleme yardımı", "Installationshilfe", "Ayuda de instalación", "Ajuda de instalação"],
  apple: [
    "In Safari, open Sroster’s home page. Tap Share, using the page menu if needed, then tap Add to Home Screen. Turn on Open as Web App if shown, then tap Add.",
    "Safari’de Sroster’ın ana sayfasını aç. Gerekirse sayfa menüsünü kullanarak Paylaş’a, ardından Ana Ekrana Ekle’ye dokun. Varsa Web Uygulaması Olarak Aç’ı etkinleştirip Ekle’ye dokun.",
    "Öffne die Sroster-Startseite in Safari. Tippe auf Teilen, bei Bedarf über das Seitenmenü, und dann auf Zum Home-Bildschirm. Aktiviere, falls angeboten, Als Web-App öffnen und tippe auf Hinzufügen.",
    "Abre la página de inicio de Sroster en Safari. Toca Compartir, desde el menú de la página si hace falta, y luego Añadir a pantalla de inicio. Si aparece Abrir como app web, actívalo y toca Añadir.",
    "Abra a página inicial do Sroster no Safari. Toque em Compartilhar, usando o menu da página se necessário, e depois em Adicionar à Tela de Início. Se aparecer Abrir como App da Web, ative a opção e toque em Adicionar.",
  ],
  browser: [
    "Open your browser’s menu and choose the option to install Sroster or add it to your home screen, if available.",
    "Tarayıcının menüsünü aç. Varsa Sroster’ı yükleme veya ana ekrana ekleme seçeneğini seç.",
    "Öffne das Browsermenü. Wähle, falls verfügbar, die Option zum Installieren von Sroster oder zum Hinzufügen zum Startbildschirm.",
    "Abre el menú del navegador y elige la opción para instalar Sroster o añadirlo a la pantalla de inicio, si está disponible.",
    "Abra o menu do navegador e, se a opção estiver disponível, instale o Sroster ou adicione-o à tela inicial.",
  ],
  close: ["Close", "Kapat", "Schließen", "Cerrar", "Fechar"],
  installing: ["Waiting for the browser", "Tarayıcı bekleniyor", "Warte auf den Browser", "Esperando al navegador", "Aguardando o navegador"],
  ready: ["Look for Sroster in your apps", "Uygulamalarında Sroster’ı ara", "Suche Sroster in deinen Apps", "Busca Sroster entre tus aplicaciones", "Procure o Sroster entre seus aplicativos"],
  canceled: ["Installation did not finish", "Yükleme tamamlanmadı", "Installation wurde nicht abgeschlossen", "La instalación no se completó", "A instalação não foi concluída"],
  failed: ["Your browser could not start installation", "Tarayıcın yüklemeyi başlatamadı", "Dein Browser konnte die Installation nicht starten", "Tu navegador no pudo iniciar la instalación", "Seu navegador não conseguiu iniciar a instalação"],
} satisfies Record<string, Translation>;
