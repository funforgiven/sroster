import type { Translation } from "./locale";
import type { PartyMemberAction } from "./party-member-lists";
import { profileEditorCopy } from "./profile-editor-copy.ts";
import { rosterTableCopy } from "./roster-table-copy.ts";
import { socialCopy } from "./social-copy.ts";

const receiptStatuses = ["queued", "dispatched", "done", "failed", "cancelled", "expired", "unconfirmed", "unavailable"] as const;
type ReceiptStatus = typeof receiptStatuses[number];

export function guildReceiptKey(status: string | undefined): ReceiptStatus | "receiptWaiting" {
  if (!status) return "receiptWaiting";
  return (receiptStatuses as readonly string[]).includes(status) ? status as ReceiptStatus : "unavailable";
}

const waitingForPublisher: Translation = ["Waiting for phBot.", "phBot bekleniyor.", "Warten auf phBot.", "Esperando a phBot.", "Aguardando o phBot."];

export const guildInviteCopy = {
  title: ["Guild invite", "Lonca daveti", "Gildeneinladung", "Invitación al gremio", "Convite para a guilda"],
  nearbyPlayer: ["Nearby player", "Yakındaki oyuncu", "Spieler in der Nähe", "Jugador cercano", "Jogador próximo"],
  choosePlayer: ["Choose a player", "Oyuncu seç", "Spieler auswählen", "Elige un jugador", "Escolha um jogador"],
  review: ["Review invitation", "Daveti incele", "Einladung prüfen", "Revisar invitación", "Revisar convite"],
  noChoices: ["No eligible nearby players reported.", "Davet edilebilecek yakında bir oyuncu bildirilmedi.", "Keine berechtigten Spieler in der Nähe gemeldet.", "No se ha informado de jugadores cercanos que se puedan invitar.", "Nenhum jogador próximo elegível foi informado."],
  sending: ["Sending invitation…", "Davet gönderiliyor…", "Einladung wird gesendet…", "Enviando invitación…", "Enviando convite…"],
  prompt: ["Invite {player} to {guild} from {character}?", "{character} ile {player} oyuncusu {guild} loncasına davet edilsin mi?", "{player} mit {character} zu {guild} einladen?", "¿Invitar a {player} a {guild} con {character}?", "Convidar {player} para {guild} com {character}?"],
  changed: ["The reviewed player or guild changed. Review the invitation again.", "İncelenen oyuncu veya lonca değişti. Daveti tekrar incele.", "Der geprüfte Spieler oder die Gilde hat sich geändert. Prüfe die Einladung erneut.", "El jugador o el gremio revisado ha cambiado. Vuelve a revisar la invitación.", "O jogador ou a guilda da revisão mudou. Revise o convite novamente."],
  confirm: ["Confirm invitation", "Daveti onayla", "Einladung bestätigen", "Confirmar invitación", "Confirmar convite"],
  cancel: rosterTableCopy.cancel,
  receiptWaiting: ["Waiting for the invitation receipt.", "Davet sonucu bekleniyor.", "Warten auf den Einladungsstatus.", "Esperando el resultado de la invitación.", "Aguardando o resultado do convite."],
  queued: waitingForPublisher,
  dispatched: ["Waiting for the player to join the guild.", "Oyuncunun loncaya katılması bekleniyor.", "Warten auf den Gildenbeitritt des Spielers.", "Esperando a que el jugador se una al gremio.", "Aguardando o jogador entrar na guilda."],
  done: ["The player joined the guild.", "Oyuncu loncaya katıldı.", "Der Spieler ist der Gilde beigetreten.", "El jugador se ha unido al gremio.", "O jogador entrou na guilda."],
  failed: ["The invitation was rejected or timed out.", "Davet reddedildi veya zaman aşımına uğradı.", "Die Einladung wurde abgelehnt oder ist abgelaufen.", "La invitación se rechazó o agotó su tiempo de espera.", "O convite foi recusado ou expirou."],
  cancelled: ["The invitation was cancelled before dispatch.", "Davet gönderilmeden önce iptal edildi.", "Die Einladung wurde vor dem Senden abgebrochen.", "La invitación se canceló antes del envío.", "O convite foi cancelado antes do envio."],
  expired: ["The invitation expired before dispatch.", "Davet gönderilmeden önce sona erdi.", "Die Einladung ist vor dem Senden abgelaufen.", "La invitación caducó antes del envío.", "O convite expirou antes do envio."],
  unconfirmed: ["The invitation could not be confirmed. Check the guild roster in phBot.", "Davet doğrulanamadı. phBot'taki lonca listesini kontrol et.", "Die Einladung konnte nicht bestätigt werden. Prüfe die Gildenliste in phBot.", "No se pudo confirmar la invitación. Consulta la lista del gremio en phBot.", "Não foi possível confirmar o convite. Confira a lista da guilda no phBot."],
  unavailable: ["This invitation receipt is unavailable.", "Bu davetin sonucu kullanılamıyor.", "Der Status dieser Einladung ist nicht verfügbar.", "El resultado de esta invitación no está disponible.", "O resultado deste convite está indisponível."],
} satisfies Record<string, Translation>;

export const guildDonationCopy = {
  title: ["Donate GP", "LP bağışla", "GP spenden", "Donar PG", "Doar PG"],
  skillPoints: ["Skill points", "Beceri puanı", "Fertigkeitspunkte", "Puntos de habilidad", "Pontos de habilidade"],
  available: ["{count} SP available", "{count} BP kullanılabilir", "{count} FP verfügbar", "{count} PH disponibles", "{count} PH disponíveis"],
  review: ["Review donation", "Bağışı incele", "Spende prüfen", "Revisar donación", "Revisar doação"],
  noReport: ["Waiting for an eligible guild and SP report.", "Uygun lonca ve beceri puanı raporu bekleniyor.", "Warten auf eine spendeberechtigte Gilde und einen FP-Bericht.", "Esperando un gremio apto y un informe de PH.", "Aguardando uma guilda elegível e um relatório de PH."],
  sending: ["Sending reviewed donation…", "İncelenen bağış gönderiliyor…", "Geprüfte Spende wird gesendet…", "Enviando la donación revisada…", "Enviando a doação revisada…"],
  prompt: ["Spend {count} SP from {character} to donate to {guild}?", "{character} karakterinden {count} BP harcanarak {guild} loncasına bağış yapılsın mı?", "{count} FP von {character} an {guild} spenden?", "¿Gastar {count} PH de {character} para donar a {guild}?", "Gastar {count} PH de {character} para doar a {guild}?"],
  changed: ["The reviewed guild or available SP changed. Review the donation again.", "İncelenen lonca veya kullanılabilir BP değişti. Bağışı tekrar incele.", "Die geprüfte Gilde oder die verfügbaren FP haben sich geändert. Prüfe die Spende erneut.", "El gremio revisado o los PH disponibles han cambiado. Vuelve a revisar la donación.", "A guilda da revisão ou os PH disponíveis mudaram. Revise a doação novamente."],
  confirm: ["Confirm donation", "Bağışı onayla", "Spende bestätigen", "Confirmar donación", "Confirmar doação"],
  cancel: rosterTableCopy.cancel,
  receiptWaiting: ["Waiting for the donation receipt.", "Bağış sonucu bekleniyor.", "Warten auf den Spendenstatus.", "Esperando el resultado de la donación.", "Aguardando o resultado da doação."],
  queued: waitingForPublisher,
  dispatched: ["Waiting for the game to confirm the donation.", "Oyunun bağışı onaylaması bekleniyor.", "Warten auf die Bestätigung der Spende durch das Spiel.", "Esperando a que el juego confirme la donación.", "Aguardando o jogo confirmar a doação."],
  done: ["The game confirmed the donation.", "Oyun bağışı onayladı.", "Das Spiel hat die Spende bestätigt.", "El juego ha confirmado la donación.", "O jogo confirmou a doação."],
  failed: ["The donation was rejected.", "Bağış reddedildi.", "Die Spende wurde abgelehnt.", "La donación se rechazó.", "A doação foi recusada."],
  cancelled: ["The donation was cancelled before dispatch.", "Bağış gönderilmeden önce iptal edildi.", "Die Spende wurde vor dem Senden abgebrochen.", "La donación se canceló antes del envío.", "A doação foi cancelada antes do envio."],
  expired: ["The donation expired before dispatch.", "Bağış gönderilmeden önce sona erdi.", "Die Spende ist vor dem Senden abgelaufen.", "La donación caducó antes del envío.", "A doação expirou antes do envio."],
  unconfirmed: ["The donation could not be confirmed. Check your SP and guild points in phBot.", "Bağış doğrulanamadı. phBot'taki beceri ve lonca puanlarını kontrol et.", "Die Spende konnte nicht bestätigt werden. Prüfe deine FP und Gildenpunkte in phBot.", "No se pudo confirmar la donación. Consulta tus PH y puntos de gremio en phBot.", "Não foi possível confirmar a doação. Confira seus PH e pontos de guilda no phBot."],
  unavailable: ["This donation receipt is unavailable.", "Bu bağışın sonucu kullanılamıyor.", "Der Status dieser Spende ist nicht verfügbar.", "El resultado de esta donación no está disponible.", "O resultado desta doação está indisponível."],
} satisfies Record<string, Translation>;

export const partyMemberActionCopy = {
  "invite-add": ["Add to invite list", "Davet listesine ekle", "Zur Einladungsliste hinzufügen", "Añadir a la lista de invitación", "Adicionar à lista de convites"],
  "invite-remove": ["Remove from invite list", "Davet listesinden kaldır", "Aus der Einladungsliste entfernen", "Quitar de la lista de invitación", "Remover da lista de convites"],
  "resurrect-add": ["Add to resurrect list", "Diriltme listesine ekle", "Zur Wiederbelebungsliste hinzufügen", "Añadir a la lista de resurrección", "Adicionar à lista de ressurreição"],
  "leader-add": ["Add to party leader list", "Grup lideri listesine ekle", "Zur Liste der Gruppenleitungen hinzufügen", "Añadir a la lista de líderes del grupo", "Adicionar à lista de líderes do grupo"],
  "protect-add": ["Add to protect list", "Koruma listesine ekle", "Zur Schutzliste hinzufügen", "Añadir a la lista de protección", "Adicionar à lista de proteção"],
  "protect-remove": ["Remove from protect list", "Koruma listesinden kaldır", "Aus der Schutzliste entfernen", "Quitar de la lista de protección", "Remover da lista de proteção"],
  "protect-clear": ["Clear protect list", "Koruma listesini temizle", "Schutzliste leeren", "Vaciar lista de protección", "Limpar lista de proteção"],
} satisfies Record<PartyMemberAction["id"], Translation>;

export const partyListCopy = {
  trigger: ["Saved list actions for {member}", "{member} için kayıtlı liste işlemleri", "Aktionen für gespeicherte Listen für {member}", "Acciones de listas guardadas para {member}", "Ações de listas salvas para {member}"],
  lists: ["Lists", "Listeler", "Listen", "Listas", "Listas"],
  title: ["Saved lists · {member}", "Kayıtlı listeler · {member}", "Gespeicherte Listen · {member}", "Listas guardadas · {member}", "Listas salvas · {member}"],
  review: ["{action} in {profile} for {character} on {server}.", "{action} · {server} sunucusundaki {character} · {profile} profili", "{action} im Profil {profile} für {character} auf {server}.", "{action} en el perfil {profile} de {character} en {server}.", "{action} no perfil {profile} de {character} em {server}."],
  before: ["{list} before", "{list} · önce", "{list} · vorher", "{list} · antes", "{list} · antes"],
  after: ["After", "Sonra", "Danach", "Después", "Depois"],
  changed: ["The saved profile changed. Review the current list again.", "Kayıtlı profil değişti. Güncel listeyi tekrar incele.", "Das gespeicherte Profil hat sich geändert. Prüfe die aktuelle Liste erneut.", "El perfil guardado ha cambiado. Vuelve a revisar la lista actual.", "O perfil salvo mudou. Revise a lista atual novamente."],
  confirm: profileEditorCopy.confirm,
  back: ["Back", "Geri", "Zurück", "Volver", "Voltar"],
  close: socialCopy.close,
  empty: profileEditorCopy.empty,
  feedback: ["Party member list save", "Grup üyesi listesini kaydetme", "Gruppenmitgliederliste speichern", "Guardado de la lista de miembros del grupo", "Salvamento da lista de membros do grupo"],
} satisfies Record<string, Translation>;
