import { alertKindCopy } from "./alert-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";
import { notesCopy } from "./notes-copy.ts";

export const deliveryStateCopy = {
  queued: ["Queued", "Sıraya alındı", "In der Warteschlange", "En cola", "Na fila"],
  sending: ["Sending", "Gönderiliyor", "Wird gesendet", "Enviando", "Enviando"],
  sent: ["Sent", "Gönderildi", "Gesendet", "Enviada", "Enviado"],
  muted: ["Muted during quiet hours", "Sessiz saatlerde susturuldu", "Während der Ruhezeit stummgeschaltet", "Silenciada durante las horas de silencio", "Silenciado durante o horário de silêncio"],
  expired: ["Expired", "Süresi doldu", "Abgelaufen", "Caducada", "Expirado"],
  cancelled: ["Cancelled", "İptal edildi", "Abgebrochen", "Cancelada", "Cancelado"],
  failed: ["Delivery failed", "Teslim edilemedi", "Zustellung fehlgeschlagen", "Error de entrega", "Falha na entrega"],
  unconfirmed: ["Delivery unconfirmed", "Teslimat doğrulanmadı", "Zustellung unbestätigt", "Entrega sin confirmar", "Entrega não confirmada"],
} satisfies Record<string, Translation>;

export const deliveryCopy = {
  pushAccepted: ["Accepted by the push service", "Bildirim hizmeti kabul etti", "Vom Push-Dienst angenommen", "Aceptada por el servicio push", "Aceito pelo serviço de push"],
  telegramAccepted: ["Accepted by Telegram", "Telegram kabul etti", "Von Telegram angenommen", "Aceptada por Telegram", "Aceito pelo Telegram"],
  unknown: ["Delivery status unavailable", "Teslimat durumu bilinmiyor", "Zustellstatus nicht verfügbar", "Estado de entrega no disponible", "Status da entrega indisponível"],
  test: alertKindCopy.test,
  latest: ["Latest delivery", "Son teslimat", "Letzte Zustellung", "Última entrega", "Última entrega"],
} satisfies Record<string, Translation>;

export const pushCopy = {
  title: ["Device push", "Cihaz bildirimleri", "Push-Benachrichtigungen", "Notificaciones push", "Notificações push"],
  loading: ["Loading push devices…", "Bildirim cihazları yükleniyor…", "Push-Geräte werden geladen…", "Cargando dispositivos push…", "Carregando dispositivos push…"],
  empty: ["No devices yet", "Henüz cihaz yok", "Noch keine Geräte", "Aún no hay dispositivos", "Nenhum dispositivo cadastrado"],
  unavailable: ["Device push is unavailable on this deployment.", "Bu kurulumda cihaz bildirimleri kullanılamıyor.", "Push-Benachrichtigungen sind in dieser Installation nicht verfügbar.", "Las notificaciones push no están disponibles en esta instalación.", "As notificações push estão indisponíveis nesta instalação."],
  unsupported: ["Use a supported browser or open Sroster from your phone’s Home Screen.", "Desteklenen bir tarayıcı kullan veya Sroster’ı telefonunun ana ekranından aç.", "Verwende einen unterstützten Browser oder öffne Sroster über den Startbildschirm deines Handys.", "Usa un navegador compatible o abre Sroster desde la pantalla de inicio de tu teléfono.", "Use um navegador compatível ou abra o Sroster pela tela inicial do seu celular."],
  name: ["Device name", "Cihaz adı", "Gerätename", "Nombre del dispositivo", "Nome do dispositivo"],
  thisBrowser: ["This browser", "Bu tarayıcı", "Dieser Browser", "Este navegador", "Este navegador"],
  enable: ["Enable push on this device", "Bu cihazda bildirimleri etkinleştir", "Push auf diesem Gerät aktivieren", "Activar push en este dispositivo", "Ativar push neste dispositivo"],
  reset: ["Reset this browser’s push subscription", "Bu tarayıcının bildirim aboneliğini sıfırla", "Push-Abonnement dieses Browsers zurücksetzen", "Restablecer la suscripción push de este navegador", "Redefinir a inscrição push deste navegador"],
  resetDone: ["Browser push subscription reset.", "Tarayıcı bildirim aboneliği sıfırlandı.", "Das Push-Abonnement des Browsers wurde zurückgesetzt.", "Se restableció la suscripción push del navegador.", "A assinatura push do navegador foi redefinida."],
  reenroll: ["Enroll this device again.", "Bu cihazı yeniden kaydet.", "Registriere dieses Gerät erneut.", "Vuelve a registrar este dispositivo.", "Cadastre este dispositivo novamente."],
  sendTest: ["Send device test alert", "Cihaza test uyarısı gönder", "Testwarnung an das Gerät senden", "Enviar alerta de prueba al dispositivo", "Enviar alerta de teste ao dispositivo"],
  remove: ["Remove device", "Cihazı kaldır", "Gerät entfernen", "Eliminar dispositivo", "Remover dispositivo"],
  startFailed: ["This browser could not start push notifications.", "Bu tarayıcı bildirimleri başlatamadı.", "Dieser Browser konnte Push-Benachrichtigungen nicht starten.", "El navegador no pudo iniciar las notificaciones push.", "O navegador não conseguiu iniciar as notificações push."],
  permissionDenied: ["Allow notifications for Sroster in the browser settings.", "Tarayıcı ayarlarında Sroster bildirimlerine izin ver.", "Erlaube Sroster-Benachrichtigungen in den Browsereinstellungen.", "Permite las notificaciones de Sroster en los ajustes del navegador.", "Permita as notificações do Sroster nas configurações do navegador."],
  enrollFailed: ["This device could not be enrolled.", "Bu cihaz kaydedilemedi.", "Dieses Gerät konnte nicht registriert werden.", "No se pudo registrar este dispositivo.", "Não foi possível cadastrar este dispositivo."],
  removeFailed: ["This device’s push subscription could not be removed.", "Bu cihazın bildirim aboneliği kaldırılamadı.", "Das Push-Abonnement dieses Geräts konnte nicht entfernt werden.", "No se pudo eliminar la suscripción push de este dispositivo.", "Não foi possível remover a inscrição push deste dispositivo."],
  resetFailed: ["This browser could not reset its push subscription.", "Tarayıcı bildirim aboneliğini sıfırlayamadı.", "Dieser Browser konnte sein Push-Abonnement nicht zurücksetzen.", "El navegador no pudo restablecer su suscripción push.", "O navegador não conseguiu redefinir a inscrição push."],
  requestFailed: ["The push request could not be completed.", "Bildirim isteği tamamlanamadı.", "Die Push-Anfrage konnte nicht abgeschlossen werden.", "No se pudo completar la solicitud de push.", "Não foi possível concluir a solicitação de push."],
} satisfies Record<string, Translation>;

export const discordCopy = {
  loading: ["Loading Discord delivery…", "Discord teslimat ayarları yükleniyor…", "Discord-Zustellung wird geladen…", "Cargando el envío a Discord…", "Carregando a entrega pelo Discord…"],
  reload: ["Reload Discord settings", "Discord ayarlarını yeniden yükle", "Discord-Einstellungen neu laden", "Volver a cargar los ajustes de Discord", "Recarregar as configurações do Discord"],
  unavailable: ["Discord delivery is unavailable on this deployment.", "Bu kurulumda Discord teslimatı kullanılamıyor.", "Discord-Zustellung ist in dieser Installation nicht verfügbar.", "El envío a Discord no está disponible en esta instalación.", "A entrega pelo Discord está indisponível nesta instalação."],
  help: ["Choose a Discord channel for your alerts. Gameplay alerts include the character name, server and a link to Sroster.", "Uyarılar için bir Discord kanalı seç. Oyun uyarıları karakter adını, sunucuyu ve Sroster bağlantısını içerir.", "Wähle einen Discord-Kanal für deine Warnungen. Spielwarnungen enthalten den Charakternamen, den Server und einen Link zu Sroster.", "Elige un canal de Discord para tus alertas. Las alertas del juego incluyen el nombre del personaje, el servidor y un enlace a Sroster.", "Escolha um canal do Discord para seus alertas. Os alertas do jogo incluem o nome do personagem, o servidor e um link para o Sroster."],
  replace: ["Replace webhook", "Webhook’u değiştir", "Webhook ersetzen", "Reemplazar webhook", "Substituir webhook"],
  add: ["Add webhook", "Webhook ekle", "Webhook hinzufügen", "Añadir webhook", "Adicionar webhook"],
  remove: ["Remove webhook", "Webhook’u kaldır", "Webhook entfernen", "Eliminar webhook", "Remover webhook"],
  url: ["Discord webhook URL", "Discord webhook adresi", "Discord-Webhook-URL", "URL del webhook de Discord", "URL do webhook do Discord"],
  save: ["Save webhook", "Webhook’u kaydet", "Webhook speichern", "Guardar webhook", "Salvar webhook"],
  cancel: notesCopy.cancel,
  enable: ["Receive Discord alerts", "Discord uyarılarını al", "Discord-Warnungen erhalten", "Recibir alertas de Discord", "Receber alertas pelo Discord"],
  sendTest: ["Send Discord test alert", "Discord’a test uyarısı gönder", "Testwarnung an Discord senden", "Enviar alerta de prueba a Discord", "Enviar alerta de teste ao Discord"],
  requestFailed: ["The Discord request could not be completed.", "Discord isteği tamamlanamadı.", "Die Discord-Anfrage konnte nicht abgeschlossen werden.", "No se pudo completar la solicitud de Discord.", "Não foi possível concluir a solicitação do Discord."],
} satisfies Record<string, Translation>;

export const telegramCopy = {
  loading: ["Loading Telegram settings…", "Telegram ayarları yükleniyor…", "Telegram-Einstellungen werden geladen…", "Cargando la configuración de Telegram…", "Carregando configurações do Telegram…"],
  unavailable: ["Telegram is unavailable on this deployment.", "Bu kurulumda Telegram kullanılamıyor.", "Telegram ist in dieser Installation nicht verfügbar.", "Telegram no está disponible en esta instalación.", "O Telegram está indisponível nesta instalação."],
  connect: ["Connect Telegram", "Telegram’ı bağla", "Telegram verbinden", "Conectar Telegram", "Conectar Telegram"],
  reconnect: ["Connect again to use the current Telegram bot.", "Güncel Telegram botunu kullanmak için yeniden bağlan.", "Verbinde Telegram erneut, um den aktuellen Bot zu nutzen.", "Vuelve a conectar para usar el bot actual de Telegram.", "Conecte novamente para usar o bot atual do Telegram."],
  connected: ["Telegram connected.", "Telegram bağlandı.", "Telegram verbunden.", "Telegram conectado.", "Telegram conectado."],
  waiting: ["Tap Start in Telegram within five minutes to finish linking.", "Bağlantıyı tamamlamak için beş dakika içinde Telegram’da Başlat’a dokun.", "Tippe innerhalb von fünf Minuten in Telegram auf Start, um die Verbindung abzuschließen.", "Pulsa Iniciar en Telegram en un plazo de cinco minutos para terminar la vinculación.", "Toque em Iniciar no Telegram em até cinco minutos para concluir a vinculação."],
  open: ["Open Telegram", "Telegram’ı aç", "Telegram öffnen", "Abrir Telegram", "Abrir Telegram"],
  newLink: ["Create a new link", "Yeni bağlantı oluştur", "Neuen Link erstellen", "Crear un enlace nuevo", "Criar um novo link"],
  cancelLink: ["Cancel link", "Bağlantıyı iptal et", "Verknüpfung abbrechen", "Cancelar enlace", "Cancelar link"],
  disconnect: ["Disconnect", "Bağlantıyı kes", "Verbindung trennen", "Desconectar", "Desconectar"],
  sendTest: ["Send test", "Test gönder", "Test senden", "Enviar prueba", "Enviar teste"],
  rules: ["Telegram notifications", "Telegram bildirimleri", "Telegram-Benachrichtigungen", "Notificaciones de Telegram", "Notificações do Telegram"],
  rulesHelp: ["Choose which enabled alerts to receive in Telegram. Gameplay alerts include the character name and server.", "Telegram’da almak istediğin etkin uyarıları seç. Oyun uyarıları karakter adını ve sunucuyu içerir.", "Wähle, welche aktivierten Warnungen du in Telegram erhalten möchtest. Spielwarnungen enthalten den Charakternamen und den Server.", "Elige qué alertas activadas quieres recibir en Telegram. Las alertas del juego incluyen el nombre del personaje y el servidor.", "Escolha quais alertas ativados deseja receber no Telegram. Os alertas do jogo incluem o nome do personagem e o servidor."],
  ruleOff: ["alert off", "uyarı kapalı", "Warnung aus", "alerta desactivada", "alerta desativado"],
} satisfies Record<string, Translation>;

export function deliveryStateLabel(state: string, channel: "push" | "discord" | "telegram", locale: Locale) {
  const t = copyFor(deliveryCopy, locale);
  if (state === "sent" && channel === "push") return t("pushAccepted");
  if (state === "sent" && channel === "telegram") return t("telegramAccepted");
  return Object.hasOwn(deliveryStateCopy, state)
    ? copyFor(deliveryStateCopy, locale)(state as keyof typeof deliveryStateCopy)
    : t("unknown");
}
