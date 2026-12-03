import { characterCopy } from "./character-copy.ts";
import { equipmentSlotCopy } from "./equipment-slot-copy.ts";
import { profileEditorCopy } from "./profile-editor-copy.ts";
import { rosterTableCopy } from "./roster-table-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";

export const gameplayCopy = {
  controls: ["Bot controls", "Bot kontrolleri", "Botsteuerung", "Controles del bot", "Controles do bot"],
  activeProfile: ["Active profile", "Etkin profil", "Aktives Profil", "Perfil activo", "Perfil ativo"],
  profileUnavailable: profileEditorCopy.profileUnavailable,
  noProfiles: ["No other selectable profiles were reported.", "Seçilebilecek başka profil bildirilmedi.", "Es wurden keine weiteren auswählbaren Profile gemeldet.", "No se informó de otros perfiles seleccionables.", "Nenhum outro perfil selecionável foi informado."],
  noCommonChoices: ["No available choice is shared by this group.", "Bu gruptaki tüm karakterler için ortak bir seçenek yok.", "Für diese Gruppe ist keine gemeinsame Auswahl verfügbar.", "No hay ninguna opción disponible para todo el grupo.", "Nenhuma opção disponível é comum a todo o grupo."],
  autoTrade: ["Auto trade", "Otomatik ticaret", "Automatischer Handel", "Comercio automático", "Comércio automático"],
  tradeUnavailable: ["Trade controls are disabled on this publisher.", "Bu eklentide ticaret kontrolleri devre dışı.", "Die Handelssteuerung ist in diesem Plugin deaktiviert.", "Los controles de comercio están desactivados en este complemento.", "Os controles de comércio estão desativados neste plugin."],
  tradeCommands: ["Trade commands", "Ticaret komutları", "Handelsbefehle", "Comandos de comercio", "Comandos de comércio"],
  tradeStart: ["Start the trade loop configured in {profile} for {name}?", "{name} için {profile} profilindeki ticaret döngüsü başlatılsın mı?", "Die in {profile} konfigurierte Handelsrunde für {name} starten?", "¿Iniciar el ciclo de comercio configurado en {profile} para {name}?", "Iniciar o ciclo de comércio configurado em {profile} para {name}?"],
  confirmStart: ["Confirm start", "Başlatmayı onayla", "Start bestätigen", "Confirmar inicio", "Confirmar início"],
  trainingRadius: ["Training radius", "Antrenman yarıçapı", "Trainingsradius", "Radio de entrenamiento", "Raio de treino"],
  applyRadius: ["Apply radius", "Yarıçapı uygula", "Radius übernehmen", "Aplicar radio", "Aplicar raio"],
  radiusReport: ["{name} · Reported radius {radius}", "{name} · Bildirilen yarıçap {radius}", "{name} · Gemeldeter Radius {radius}", "{name} · Radio informado {radius}", "{name} · Raio informado {radius}"],
  confirmReturn: rosterTableCopy.confirmReturn,
  confirmDisconnect: rosterTableCopy.confirmDisconnect,
  disconnectNamed: ["Disconnect {name} on {server} from the game?", "{server} sunucusundaki {name} karakterinin oyun bağlantısı kesilsin mi?", "{name} auf {server} vom Spiel trennen?", "¿Desconectar del juego a {name} en {server}?", "Desconectar {name} de {server} do jogo?"],
  cancel: rosterTableCopy.cancel,
  players: characterCopy.nearbyPlayers,
  tracking: ["Player tracking", "Oyuncu takibi", "Spieler verfolgen", "Seguimiento de jugadores", "Acompanhamento de jogadores"],
  tracing: ["Tracing a player", "Bir oyuncu takip ediliyor", "Folgt einem Spieler", "Siguiendo a un jugador", "Seguindo um jogador"],
  traceInactive: ["Trace inactive", "Takip etkin değil", "Folgen inaktiv", "Seguimiento inactivo", "Acompanhamento inativo"],
  partyInRange: ["Party members in range: {names}", "Menzildeki grup üyeleri: {names}", "Gruppenmitglieder in Reichweite: {names}", "Miembros del grupo al alcance: {names}", "Membros do grupo ao alcance: {names}"],
  playersInRange: ["Players in range: {names}", "Menzildeki oyuncular: {names}", "Spieler in Reichweite: {names}", "Jugadores al alcance: {names}", "Jogadores ao alcance: {names}"],
  noNearby: ["Nearby player observations are unavailable for this report.", "Bu raporda yakındaki oyuncu gözlemleri kullanılamıyor.", "Dieser Bericht enthält keine Angaben zu Spielern in der Nähe.", "Este informe no dispone de observaciones de jugadores cercanos.", "As observações de jogadores próximos estão indisponíveis neste relatório."],
  recent: ["Recent commands", "Son komutlar", "Letzte Befehle", "Comandos recientes", "Comandos recentes"],
  noRecent: ["No recent commands.", "Yakın zamanda komut yok.", "Keine kürzlichen Befehle.", "No hay comandos recientes.", "Nenhum comando recente."],
  setRadius: ["Set training radius to {radius}", "Antrenman yarıçapını {radius} olarak ayarla", "Trainingsradius auf {radius} setzen", "Ajustar el radio de entrenamiento a {radius}", "Definir raio de treino para {radius}"],
  chooseProfile: ["Choose a profile", "Profil seç", "Profil auswählen", "Elige un perfil", "Escolha um perfil"],
  chooseArea: ["Choose a training area", "Antrenman alanı seç", "Trainingsgebiet auswählen", "Elige una zona de entrenamiento", "Escolha uma área de treino"],
  choosePlayer: ["Choose a player", "Oyuncu seç", "Spieler auswählen", "Elige un jugador", "Escolha um jogador"],
  profile: characterCopy.profile,
  area: characterCopy.training,
  player: profileEditorCopy.player,
  batchProfile: ["Change selected profiles", "Seçilenlerin profilini değiştir", "Profile der Auswahl ändern", "Cambiar perfiles seleccionados", "Alterar perfis selecionados"],
  batchArea: ["Change selected training areas", "Seçilenlerin antrenman alanlarını değiştir", "Trainingsgebiete der Auswahl ändern", "Cambiar zonas de entrenamiento seleccionadas", "Alterar áreas de treino selecionadas"],
  batchTrace: ["Trace with selected characters", "Seçilen karakterlerle takip et", "Mit den ausgewählten Charakteren folgen", "Seguir con los personajes seleccionados", "Seguir com os personagens selecionados"],
  changeProfile: ["Change profile to {name}", "Profili {name} olarak değiştir", "Profil zu {name} wechseln", "Cambiar el perfil a {name}", "Alterar perfil para {name}"],
  changeArea: ["Change training area to {name}", "Antrenman alanını {name} olarak değiştir", "Trainingsgebiet zu {name} wechseln", "Cambiar la zona de entrenamiento a {name}", "Alterar área de treino para {name}"],
  tracePlayer: ["Trace {name}", "{name} oyuncusunu takip et", "{name} folgen", "Seguir a {name}", "Seguir {name}"],
  donation: ["Donate {count} SP to {guild}", "{guild} loncasına {count} BP bağışla", "{count} FP an {guild} spenden", "Donar {count} PH a {guild}", "Doar {count} PH à {guild}"],
  invite: ["Invite {name} to {guild}", "{name} oyuncusunu {guild} loncasına davet et", "{name} zu {guild} einladen", "Invitar a {name} a {guild}", "Convidar {name} para {guild}"],
  transitions: ["Character actions", "Karakter işlemleri", "Charakteraktionen", "Acciones del personaje", "Ações do personagem"],
  jobSuit: equipmentSlotCopy.jobSuit,
  suitOn: ["Put on the job suit for {names}?", "{names} için meslek kıyafeti giyilsin mi?", "Berufskleidung für {names} anlegen?", "¿Poner el traje de profesión a {names}?", "Vestir o traje de profissão em {names}?"],
  suitOff: ["Take off the job suit for {names}?", "{names} için meslek kıyafeti çıkarılsın mı?", "Berufskleidung für {names} ablegen?", "¿Quitar el traje de profesión a {names}?", "Tirar o traje de profissão de {names}?"],
  leave: ["Leave the party with {names}?", "{names} gruptan ayrılsın mı?", "Mit {names} die Gruppe verlassen?", "¿Salir del grupo con {names}?", "Sair do grupo com {names}?"],
  confirm: ["Confirm", "Onayla", "Bestätigen", "Confirmar", "Confirmar"],
} satisfies Record<string, Translation>;

export const reverseDestinationCopy = {
  last_return: ["Last return point", "Son dönüş noktası", "Letzter Rückkehrpunkt", "Último punto de retorno", "Último ponto de retorno"],
  last_death: ["Last death point", "Son ölüm noktası", "Letzter Todesort", "Último punto de muerte", "Último local de morte"],
  party_member: ["A party member", "Bir grup üyesi", "Ein Gruppenmitglied", "Un miembro del grupo", "Um membro do grupo"],
  place: ["A place", "Bir yer", "Ein Ort", "Un lugar", "Um lugar"],
} satisfies Record<string, Translation>;

export const reverseCopy = {
  return: ["Reverse return", "Ters dönüş", "Rückkehr umkehren", "Regreso inverso", "Retorno reverso"],
  pickPlace: ["Pick a place", "Bir yer seç", "Ort auswählen", "Elegir un lugar", "Escolher um lugar"],
  changePlace: ["Change place: {place}", "Yeri değiştir: {place}", "Ort ändern: {place}", "Cambiar lugar: {place}", "Alterar local: {place}"],
  pickHelp: ["Choose a Reverse Return destination for the selected characters.", "Seçilen karakterler için ters dönüş hedefi seç.", "Wähle ein Ziel für die umgekehrte Rückkehr der ausgewählten Charaktere.", "Elige un destino de regreso inverso para los personajes seleccionados.", "Escolha um destino de retorno reverso para os personagens selecionados."],
  search: ["Search places", "Yerleri ara", "Orte suchen", "Buscar lugares", "Buscar lugares"],
  places: ["Places", "Yerler", "Orte", "Lugares", "Lugares"],
  unavailable: ["Reverse Return places are unavailable.", "Ters dönüş yerleri kullanılamıyor.", "Orte für die umgekehrte Rückkehr sind nicht verfügbar.", "Los destinos de regreso inverso no están disponibles.", "Os destinos de retorno reverso estão indisponíveis."],
  noShared: ["There are no places available to every selected character.", "Seçilen tüm karakterler için ortak bir yer yok.", "Es gibt keine Orte, die allen ausgewählten Charakteren zur Verfügung stehen.", "No hay lugares disponibles para todos los personajes seleccionados.", "Nenhum lugar está disponível para todos os personagens selecionados."],
  noMatch: ["No matching places.", "Eşleşen yer yok.", "Keine passenden Orte.", "No hay lugares que coincidan.", "Nenhum lugar correspondente."],
  destination: ["Reverse destination", "Ters dönüş hedefi", "Ziel der umgekehrten Rückkehr", "Destino de regreso inverso", "Destino de retorno reverso"],
  partyMember: ["Party member", "Grup üyesi", "Gruppenmitglied", "Miembro del grupo", "Membro do grupo"],
  choose: ["Choose a destination", "Hedef seç", "Ziel auswählen", "Elige un destino", "Escolha um destino"],
  partyUnavailable: ["Party destinations are unavailable.", "Grup üyesi hedefleri kullanılamıyor.", "Gruppenmitglieder sind als Ziel derzeit nicht verfügbar.", "Los destinos de grupo no están disponibles.", "Os destinos de grupo estão indisponíveis."],
  scrollStatusUnavailable: ["Reverse Return scroll status is unavailable.", "Ters dönüş parşömeni durumu alınamıyor.", "Der Status der Schriftrollen für die umgekehrte Rückkehr ist nicht verfügbar.", "El estado de los pergaminos de regreso inverso no está disponible.", "O estado dos pergaminhos de retorno reverso está indisponível."],
  noParty: ["No party member is eligible for every selected character.", "Seçilen tüm karakterlerin gidebileceği ortak bir grup üyesi yok.", "Kein Gruppenmitglied ist für alle ausgewählten Charaktere als Ziel verfügbar.", "Ningún miembro del grupo es un destino válido para todos los personajes seleccionados.", "Nenhum membro do grupo é um destino válido para todos os personagens selecionados."],
  online: ["Each character must be online and alive.", "Her karakter çevrimiçi ve hayatta olmalı.", "Alle Charaktere müssen online und am Leben sein.", "Cada personaje debe estar en línea y con vida.", "Cada personagem precisa estar online e vivo."],
  busy: ["A recent Reverse request is still settling.", "Son ters dönüş isteği henüz tamamlanmadı.", "Eine kürzliche Anfrage zur umgekehrten Rückkehr läuft noch.", "Una solicitud de regreso inverso reciente sigue en curso.", "Uma solicitação recente de retorno reverso ainda está em andamento."],
  noScroll: ["Each character needs a Reverse Return Scroll.", "Her karakterin bir ters dönüş parşömeni olmalı.", "Jeder Charakter benötigt eine Schriftrolle für die umgekehrte Rückkehr.", "Cada personaje necesita un pergamino de regreso inverso.", "Cada personagem precisa de um pergaminho de retorno reverso."],
  prompt: ["Use one Reverse Return Scroll per character to send {names} to {destination}?", "{names} için kişi başına bir ters dönüş parşömeni kullanıp {destination} hedefine gidilsin mi?", "Eine Schriftrolle pro Charakter verwenden, um {names} nach {destination} zu schicken?", "¿Usar un pergamino de regreso inverso por personaje para enviar a {names} a {destination}?", "Usar um pergaminho de retorno reverso por personagem para enviar {names} para {destination}?"],
  confirm: ["Confirm Reverse", "Ters dönüşü onayla", "Umgekehrte Rückkehr bestätigen", "Confirmar regreso inverso", "Confirmar retorno reverso"],
  review: ["Review Reverse", "Ters dönüşü incele", "Umgekehrte Rückkehr prüfen", "Revisar regreso inverso", "Revisar retorno reverso"],
  receipt: ["Reverse return · {destination}", "Ters dönüş · {destination}", "Umgekehrte Rückkehr · {destination}", "Regreso inverso · {destination}", "Retorno reverso · {destination}"],
  cancel: rosterTableCopy.cancel,
} satisfies Record<string, Translation>;

export function reverseDestination(mode: unknown, target?: string, locale: Locale = "en") {
  if (typeof mode !== "string" || !Object.hasOwn(reverseDestinationCopy, mode)) return copyFor(reverseCopy, locale)("return");
  return target || copyFor(reverseDestinationCopy, locale)(mode as keyof typeof reverseDestinationCopy);
}
