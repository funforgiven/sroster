import type { Translation } from "./locale";

export const expiryWarningCopy = {
  title: ["Premium and VIP", "Premium ve VIP", "Premium und VIP", "Premium y VIP", "Premium e VIP"],
  help: ["Choose how the roster and character Overview warn when phBot provides a Premium or VIP timer.", "phBot bir Premium veya VIP süresi sağladığında karakter listesi ve Genel Bakış’ın nasıl uyaracağını seç.", "Lege fest, wie die Charakterliste und die Übersicht warnen, wenn phBot eine Restlaufzeit für Premium oder VIP liefert.", "Elige cómo avisan la lista de personajes y la vista general cuando phBot informa del tiempo restante de Premium o VIP.", "Escolha como a lista e a visão geral do personagem avisam quando o phBot informa o tempo restante de Premium ou VIP."],
  warn: ["Warn", "Uyar", "Warnen", "Avisar", "Avisar"],
  show: ["Show", "Göster", "Anzeigen", "Mostrar", "Mostrar"],
  oneDay: ["1 day before", "1 gün önce", "1 Tag vorher", "1 día antes", "1 dia antes"],
  days: ["{count} days before", "{count} gün önce", "{count} Tage vorher", "{count} días antes", "{count} dias antes"],
  color: ["In color", "Renkli", "Farbig", "En color", "Em cores"],
  pulsing: ["Pulsing", "Yanıp sönerek", "Pulsierend", "Intermitente", "Pulsante"],
  loading: ["Loading warning preferences…", "Uyarı tercihleri yükleniyor…", "Warneinstellungen werden geladen…", "Cargando preferencias de aviso…", "Carregando preferências de aviso…"],
  saved: ["Warning preferences saved.", "Uyarı tercihleri kaydedildi.", "Warneinstellungen gespeichert.", "Preferencias de aviso guardadas.", "Preferências de aviso salvas."],
} satisfies Record<string, Translation>;
