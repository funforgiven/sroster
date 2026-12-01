import { eventDetailCopy, eventKindCopy, historyCopy } from "./history-copy.ts";
import { notesCopy } from "./notes-copy.ts";
import { shellCopy } from "./shell-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";

export const alertKindCopy = {
  game_disconnect: ["Disconnected from the game", "Oyun bağlantısı kesildi", "Spielverbindung getrennt", "Desconexión del juego", "Conexão com o jogo perdida"],
  back_in_game: eventKindCopy.back_in_game,
  hunter: ["Hunter or trader nearby", "Yakında avcı veya tüccar var", "Jäger oder Händler in der Nähe", "Cazador o comerciante cerca", "Caçador ou comerciante por perto"],
  thief: ["Thief nearby", "Yakında hırsız var", "Dieb in der Nähe", "Ladrón cerca", "Ladrão por perto"],
  offline: eventKindCopy.offline,
  observed_bot_stop: ["Bot stopped on its own", "Bot kendiliğinden durdu", "Bot hat selbstständig angehalten", "El bot se detuvo solo", "O bot parou sozinho"],
  no_progress: ["Stuck: no progress", "Takıldı: ilerleme yok", "Festgefahren: kein Fortschritt", "Atascado: sin progreso", "Travado: sem progresso"],
  level_up: ["Level up", "Seviye atladı", "Stufenaufstieg", "Subida de nivel", "Subiu de nível"],
  death: ["Died", "Öldü", "Gestorben", "Murió", "Morreu"],
  repeated_deaths: ["Three deaths in 30 minutes", "30 dakikada üç ölüm", "Drei Tode in 30 Minuten", "Tres muertes en 30 minutos", "Três mortes em 30 minutos"],
  transport_death: ["Pet or transport died", "Hayvan veya binek öldü", "Begleiter oder Reittier gestorben", "Murió la mascota o la montura", "O pet ou a montaria morreu"],
  attack: ["Attacked by a player", "Bir oyuncu saldırdı", "Angriff durch einen Spieler", "Ataque de un jugador", "Ataque de outro jogador"],
  gm: ["GM nearby", "Yakında GM var", "GM in der Nähe", "GM cerca", "GM por perto"],
  gm_message: ["GM message", "GM mesajı", "GM-Nachricht", "Mensaje de GM", "Mensagem de GM"],
  private_message: ["Private message", "Özel mesaj", "Private Nachricht", "Mensaje privado", "Mensagem privada"],
  reminder: shellCopy.reminders,
  unique: ["Unique spawned", "Benzersiz canavar ortaya çıktı", "Einzigartiges Monster erschienen", "Apareció un monstruo único", "Um monstro único apareceu"],
  alchemy: ["Alchemy finished", "Simya tamamlandı", "Alchemie abgeschlossen", "Alquimia completada", "Alquimia concluída"],
  stall_sale: ["Stall sale", "Tezgâh satışı", "Standverkauf", "Venta del puesto", "Venda da banca"],
  entitlement_ending: eventKindCopy.entitlement_ending,
  rare_drop: ["Rare equipment drop", "Nadir ekipman düştü", "Seltene Ausrüstung erbeutet", "Se obtuvo equipo raro", "Equipamento raro obtido"],
  drop: ["Standard equipment drop", "Normal ekipman düştü", "Normale Ausrüstung erbeutet", "Se obtuvo equipo normal", "Equipamento comum obtido"],
  drop_weapons: ["Weapon drop", "Silah düştü", "Waffe erbeutet", "Se obtuvo un arma", "Arma obtida"],
  drop_armor: ["Armor drop", "Zırh düştü", "Rüstung erbeutet", "Se obtuvo una armadura", "Armadura obtida"],
  drop_shields: ["Shield drop", "Kalkan düştü", "Schild erbeutet", "Se obtuvo un escudo", "Escudo obtido"],
  drop_accessories: ["Accessory drop", "Aksesuar düştü", "Schmuck erbeutet", "Se obtuvo un accesorio", "Acessório obtido"],
  item_watch: ["Watched item acquired", "Listedeki eşya edinildi", "Beobachteter Gegenstand erhalten", "Se obtuvo un objeto de tu lista", "Item da sua lista obtido"],
  test: ["Test alert", "Test uyarısı", "Testwarnung", "Alerta de prueba", "Alerta de teste"],
} satisfies Record<string, Translation>;

export const alertCopy = {
  alerts: shellCopy.alerts,
  notifications: shellCopy.notifications,
  close: notesCopy.close,
  add: notesCopy.add,
  remove: notesCopy.remove,
  markRead: notesCopy.markRead,
  markAll: ["Mark all as read", "Tümünü okundu olarak işaretle", "Alle als gelesen markieren", "Marcar todas como leídas", "Marcar todas como lidas"],
  unread: ["Unread", "Okunmamış", "Ungelesen", "Sin leer", "Não lido"],
  unreadCount: ["{count} unread", "{count} okunmamış", "{count} ungelesen", "{count} sin leer", "{count} não lidas"],
  allAlerts: ["All alerts", "Tüm uyarılar", "Alle Warnungen", "Todas las alertas", "Todos os alertas"],
  recent: ["Recent alerts", "Son uyarılar", "Letzte Warnungen", "Alertas recientes", "Alertas recentes"],
  loading: ["Loading alerts…", "Uyarılar yükleniyor…", "Warnungen werden geladen…", "Cargando alertas…", "Carregando alertas…"],
  empty: ["No alerts yet.", "Henüz uyarı yok.", "Noch keine Warnungen.", "Todavía no hay alertas.", "Ainda não há alertas."],
  unknown: ["Gameplay alert", "Oyun uyarısı", "Spielwarnung", "Alerta del juego", "Alerta do jogo"],
  region: ["Region {id}", "Bölge {id}", "Region {id}", "Región {id}", "Região {id}"],
  stalledFor: ["No progress for at least {minutes} min", "En az {minutes} dakikadır ilerleme yok", "Seit mindestens {minutes} Min. kein Fortschritt", "Sin progreso durante al menos {minutes} min", "Sem progresso há pelo menos {minutes} min"],
  reload: ["Reload settings", "Ayarları yeniden yükle", "Einstellungen neu laden", "Volver a cargar los ajustes", "Recarregar configurações"],
  delivery: ["Where to send alerts", "Uyarıların gönderileceği yer", "Ziele für Warnungen", "Dónde enviar las alertas", "Onde enviar os alertas"],
  inApp: ["In the app", "Uygulamada", "In der App", "En la aplicación", "No aplicativo"],
  sendTest: ["Send test alert", "Test uyarısı gönder", "Testwarnung senden", "Enviar alerta de prueba", "Enviar alerta de teste"],
  triggers: ["What sends an alert", "Uyarı gönderen olaylar", "Auslöser für Warnungen", "Qué activa una alerta", "O que dispara um alerta"],
  stopped: ["Botting stopped", "Botun durması", "Botbetrieb unterbrochen", "Bot detenido", "Bot parado"],
  people: ["People around you", "Çevrendeki oyuncular", "Spieler in der Nähe", "Jugadores cercanos", "Jogadores próximos"],
  progress: ["Progress and loot", "İlerleme ve ganimet", "Fortschritt und Beute", "Progreso y botín", "Progresso e espólios"],
  drops: historyCopy.drops,
  messageHelp: ["Message alerts need publisher opt-in. They show the arrival type and time to the character owner.", "Mesaj uyarıları yayıncıda etkinleştirilmelidir. Karakter sahibi mesajın türünü ve geliş saatini görür.", "Nachrichtenwarnungen müssen im Publisher aktiviert sein. Der Charakterbesitzer sieht die Art und den Zeitpunkt der Nachricht.", "Las alertas de mensajes deben habilitarse en el publicador. El propietario del personaje ve el tipo de mensaje y la hora de llegada.", "Os alertas de mensagens precisam ser ativados no publicador. O dono do personagem vê o tipo e o horário da mensagem."],
  entitlementHelp: ["Alerts at under 3 days and under 1 day when the publisher has a native expiry reading.", "Yayıncıda oyundan gelen süre bilgisi varsa 3 ve 1 günden az kaldığında uyarır.", "Warnungen bei weniger als 3 und weniger als 1 Tag, sobald der Publisher eine native Laufzeit erhält.", "Avisa cuando quedan menos de 3 días y menos de 1 día si el publicador recibe el vencimiento del juego.", "Avisa quando restam menos de 3 dias e menos de 1 dia se o publicador receber o vencimento do jogo."],
  after: ["No progress after", "İlerleme yoksa uyar", "Warnen ohne Fortschritt nach", "Avisar si no hay progreso tras", "Avisar sem progresso após"],
  minutes: ["{count} minutes", "{count} dakika", "{count} Minuten", "{count} minutos", "{count} minutos"],
  watch: ["Items on my list", "Listemdeki eşyalar", "Gegenstände auf meiner Liste", "Objetos de mi lista", "Itens da minha lista"],
  watchHelp: ["Match terms against item names from recorded drops, pickups, and completed player trades.", "Terimler, kaydedilen ganimetlerin, toplanan eşyaların ve tamamlanan oyuncu takaslarından alınan eşyaların adlarıyla eşleştirilir.", "Die Suche erfasst Gegenstandsnamen aus aufgezeichneter Beute, aufgesammelten Gegenständen und abgeschlossenen Tauschgeschäften zwischen Spielern.", "Busca términos en los nombres de objetos del botín registrado, de objetos recogidos y de intercambios completados entre jugadores.", "Compare os termos com os nomes de itens de espólios registrados, coletas e trocas concluídas entre jogadores."],
  watchInput: ["Item name or words", "Eşya adı veya sözcükler", "Gegenstandsname oder Wörter", "Nombre del objeto o palabras", "Nome do item ou palavras"],
  removeTerm: ["Remove {term}", "{term} terimini kaldır", "{term} entfernen", "Quitar {term}", "Remover {term}"],
  shared: ["Include characters shared with me", "Benimle paylaşılan karakterleri dahil et", "Für mich freigegebene Charaktere einbeziehen", "Incluir personajes compartidos conmigo", "Incluir personagens compartilhados comigo"],
} satisfies Record<string, Translation>;

export const quietHoursCopy = {
  title: ["Quiet hours", "Sessiz saatler", "Ruhezeiten", "Horas de silencio", "Horário de silêncio"],
  help: ["Mute external alerts during a daily window in your time zone.", "Saat dilimine göre her gün belirli saatlerde harici uyarıları sustur.", "Schalte externe Warnungen täglich zu festen Zeiten in deiner Zeitzone stumm.", "Silencia las alertas externas durante un intervalo diario en tu zona horaria.", "Silencie alertas externos durante um intervalo diário no seu fuso horário."],
  active: ["Your quiet period is active.", "Sessiz saatler etkin.", "Deine Ruhezeit ist aktiv.", "Tu periodo de silencio está activo.", "Seu período de silêncio está ativo."],
  loading: ["Loading quiet hours…", "Sessiz saatler yükleniyor…", "Ruhezeiten werden geladen…", "Cargando las horas de silencio…", "Carregando o horário de silêncio…"],
  enable: ["Enable quiet hours", "Sessiz saatleri etkinleştir", "Ruhezeiten aktivieren", "Activar horas de silencio", "Ativar horário de silêncio"],
  window: ["Daily quiet window", "Günlük sessiz saatler", "Tägliche Ruhezeit", "Intervalo de silencio diario", "Intervalo de silêncio diário"],
  start: ["Start", "Başlangıç", "Beginn", "Inicio", "Início"],
  end: ["End", "Bitiş", "Ende", "Fin", "Fim"],
  timezone: ["Time zone", "Saat dilimi", "Zeitzone", "Zona horaria", "Fuso horário"],
  exceptions: ["Allow during quiet hours", "Sessiz saatlerde izin ver", "Während der Ruhezeit zulassen", "Permitir durante las horas de silencio", "Permitir durante o horário de silêncio"],
  save: ["Save quiet hours", "Sessiz saatleri kaydet", "Ruhezeiten speichern", "Guardar horas de silencio", "Salvar horário de silêncio"],
  discard: ["Discard changes", "Değişiklikleri at", "Änderungen verwerfen", "Descartar cambios", "Descartar alterações"],
  saved: ["Quiet hours saved.", "Sessiz saatler kaydedildi.", "Ruhezeiten gespeichert.", "Horas de silencio guardadas.", "Horário de silêncio salvo."],
} satisfies Record<string, Translation>;

export const alertGroupCopy = {
  title: ["By group", "Gruba göre", "Nach Gruppe", "Por grupo", "Por grupo"],
  help: ["Mute alerts for a group’s characters. Enabled switches follow your general alert rules.", "Bir gruptaki karakterlerin uyarılarını sustur. Kullanılabilen seçenekler genel uyarı kurallarına bağlıdır.", "Schalte Warnungen für die Charaktere einer Gruppe stumm. Die verfügbaren Schalter richten sich nach deinen allgemeinen Warnregeln.", "Silencia las alertas de los personajes de un grupo. Los controles disponibles siguen tus reglas generales de alertas.", "Silencie os alertas dos personagens de um grupo. As opções disponíveis seguem suas regras gerais de alertas."],
  loading: ["Loading group rules…", "Grup kuralları yükleniyor…", "Gruppenregeln werden geladen…", "Cargando reglas del grupo…", "Carregando regras do grupo…"],
  unavailable: ["This roster group is unavailable.", "Bu karakter grubu kullanılamıyor.", "Diese Charaktergruppe ist nicht verfügbar.", "Este grupo de personajes no está disponible.", "Este grupo de personagens está indisponível."],
  empty: ["Create a group on the roster to set its alerts.", "Uyarılarını ayarlamak için karakter listesinde bir grup oluştur.", "Erstelle in der Charakterliste eine Gruppe, um ihre Warnungen einzustellen.", "Crea un grupo en la lista de personajes para configurar sus alertas.", "Crie um grupo na lista de personagens para configurar seus alertas."],
  muted: ["{count} muted", "{count} susturuldu", "{count} stummgeschaltet", "{count} silenciadas", "{count} silenciados"],
  general: ["Follows general rules", "Genel kuralları izler", "Verwendet allgemeine Regeln", "Sigue las reglas generales", "Segue as regras gerais"],
  forGroup: ["Alerts for {group}", "{group} grubu için uyarılar", "Warnungen für {group}", "Alertas de {group}", "Alertas de {group}"],
  off: ["Off in general rules", "Genel kurallarda kapalı", "In den allgemeinen Regeln deaktiviert", "Desactivada en las reglas generales", "Desativado nas regras gerais"],
} satisfies Record<string, Translation>;

export const alertGuideCopy = {
  rules: ["Pick the events that matter", "Önemli olayları seç", "Wähle wichtige Ereignisse", "Elige los eventos que te importan", "Escolha os eventos que importam"],
  rulesHelp: ["Enable the alerts you want to receive and check Recent alerts for reports from your characters.", "Almak istediğin uyarıları etkinleştir. Karakterlerinin bildirimleri için Son uyarılar’a bak.", "Aktiviere die gewünschten Warnungen. Unter Letzte Warnungen findest du Meldungen zu deinen Charakteren.", "Activa las alertas que quieras recibir y consulta Alertas recientes para ver los avisos de tus personajes.", "Ative os alertas que deseja receber e confira os avisos dos seus personagens em Alertas recentes."],
  channels: ["Choose a delivery channel", "Bir teslimat kanalı seç", "Wähle einen Zustellkanal", "Elige un canal de envío", "Escolha um canal de entrega"],
  channelsHelp: ["Set up browser push or Discord separately. Quiet hours control when external messages are sent.", "Tarayıcı bildirimlerini ve Discord’u ayrı ayrı ayarla. Sessiz saatler dışarıya ne zaman mesaj gönderileceğini belirler.", "Richte Browser-Push und Discord separat ein. Die Ruhezeiten bestimmen, wann externe Nachrichten gesendet werden.", "Configura las notificaciones push del navegador y Discord por separado. Las horas de silencio controlan cuándo se envían los mensajes externos.", "Configure as notificações push do navegador e o Discord separadamente. O horário de silêncio define quando as mensagens externas são enviadas."],
} satisfies Record<string, Translation>;

export type AlertPosition = { region: number; x: number; y: number; zone?: string };

export function alertKindLabel(kind: string, locale: Locale) {
  return Object.hasOwn(alertKindCopy, kind)
    ? copyFor(alertKindCopy, locale)(kind as keyof typeof alertKindCopy)
    : copyFor(alertCopy, locale)("unknown");
}

export function alertTitle(kind: string, amount: number | null, locale: Locale) {
  if (kind === "no_progress" && amount !== null) {
    return copyFor(alertCopy, locale)("stalledFor", { minutes: amount.toLocaleString(locale) });
  }
  const label = alertKindLabel(kind, locale);
  if (kind === "entitlement_ending" && amount !== null) {
    return `${label} · ${copyFor(eventDetailCopy, locale)(amount === 1 ? "entitlementOneDay" : "entitlementDays", {
      number: amount.toLocaleString(locale),
    })}`;
  }
  return kind === "level_up" && amount !== null ? `${label} · ${amount.toLocaleString(locale)}` : label;
}

export function alertLocation(position: AlertPosition, locale: Locale) {
  const area = position.zone ?? copyFor(alertCopy, locale)("region", { id: String(position.region) });
  const coordinate = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 });
  return `${area} · X ${coordinate.format(position.x)} · Y ${coordinate.format(position.y)}`;
}

export function alertAge(at: number, now: number, locale: Locale) {
  const relative = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const seconds = Math.max(0, now - at);
  if (seconds < 60) return relative.format(-seconds, "second");
  if (seconds < 3600) return relative.format(-Math.floor(seconds / 60), "minute");
  if (seconds < 86400) return relative.format(-Math.floor(seconds / 3600), "hour");
  return relative.format(-Math.floor(seconds / 86400), "day");
}
