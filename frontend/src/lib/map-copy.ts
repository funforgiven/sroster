import { historyCopy } from "./history-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";
import { shellCopy } from "./shell-copy.ts";
import { statisticsCopy } from "./statistics-copy.ts";

export const mapCopy = {
  worldMap: shellCopy.map,
  viewMode: ["Map view mode", "Harita görünüm modu", "Kartenansicht", "Modo de vista del mapa", "Modo de visualização do mapa"],
  mapTab: ["Map", "Harita", "Karte", "Mapa", "Mapa"],
  world3dTab: ["3D", "3B", "3D", "3D", "3D"],
  loading3d: ["Loading 3D viewer…", "3B görüntüleyici yükleniyor…", "3D-Ansicht wird geladen…", "Cargando el visor 3D…", "Carregando o visualizador 3D…"],
  liveVitals: ["Live vitals for {name}", "{name} için canlı durum", "Aktuelle Werte für {name}", "Datos vitales en directo de {name}", "Dados vitais ao vivo de {name}"],
  live: shellCopy.live,
  character: shellCopy.character,
  position: statisticsCopy.position,
  updated: ["Updated", "Güncelleme", "Aktualisiert", "Actualizado", "Atualizado"],
  drops: historyCopy.drops,
  loading: ["Loading map…", "Harita yükleniyor…", "Karte wird geladen…", "Cargando el mapa…", "Carregando o mapa…"],
  livePanel: ["Live panel", "Canlı panel", "Live-Ansicht", "Panel en directo", "Painel ao vivo"],
  liveCharacter: ["Character in the live panel", "Canlı paneldeki karakter", "Charakter in der Live-Ansicht", "Personaje del panel en directo", "Personagem no painel ao vivo"],
  focusCharacter: ["Focus character", "Odaklanılacak karakter", "Charakter im Fokus", "Personaje en foco", "Personagem em foco"],
  chooseCharacter: ["Choose a character", "Karakter seç", "Charakter auswählen", "Elige un personaje", "Escolha um personagem"],
  openCharacter: ["Open {name}", "{name} karakterini aç", "{name} öffnen", "Abrir a {name}", "Abrir {name}"],
  noPosition: ["This character has no available map position.", "Bu karakterin harita konumu kullanılamıyor.", "Für diesen Charakter ist keine Kartenposition verfügbar.", "La posición de este personaje no está disponible.", "A posição deste personagem não está disponível."],
  waiting: ["Waiting for character positions.", "Karakter konumları bekleniyor.", "Warte auf Charakterpositionen.", "Esperando las posiciones de los personajes.", "Aguardando as posições dos personagens."],
  recoverDraft: ["Recover script draft", "Betik taslağını kurtar", "Skriptentwurf wiederherstellen", "Recuperar el borrador del script", "Recuperar o rascunho do script"],
  draftText: ["Your script text", "Betik metnin", "Dein Skripttext", "Texto de tu script", "Texto do seu script"],
  region: ["Region {id}", "Bölge {id}", "Region {id}", "Región {id}", "Região {id}"],
  lastPosition: ["Last known position", "Bilinen son konum", "Letzte bekannte Position", "Última posición conocida", "Última posição conhecida"],
  recenter: ["Recenter", "Yeniden ortala", "Neu zentrieren", "Volver a centrar", "Recentralizar"],
  events: historyCopy.events,
  pickDestination: ["Pick route destination", "Rota hedefini seç", "Routenziel auswählen", "Elegir destino de la ruta", "Escolher destino da rota"],
  closeWaypoints: ["Close waypoint editor", "Rota noktası düzenleyicisini kapat", "Wegpunkteditor schließen", "Cerrar editor de puntos de ruta", "Fechar editor de pontos da rota"],
  closePlanner: ["Close planner", "Planlayıcıyı kapat", "Planer schließen", "Cerrar planificador", "Fechar planejador"],
  planWaypoints: ["Plan with waypoints", "Rota noktalarıyla planla", "Mit Wegpunkten planen", "Planificar con puntos de ruta", "Planejar com pontos da rota"],
  planRoute: ["Plan route", "Rota planla", "Route planen", "Planificar ruta", "Planejar rota"],
  showAll: ["Show all", "Tümünü göster", "Alle anzeigen", "Mostrar todo", "Mostrar tudo"],
  zoomOut: ["Zoom out", "Uzaklaştır", "Verkleinern", "Alejar", "Diminuir zoom"],
  zoom: ["Zoom", "Yakınlaştırma", "Zoom", "Zoom", "Zoom"],
  zoomIn: ["Zoom in", "Yakınlaştır", "Vergrößern", "Acercar", "Aumentar zoom"],
  placement: ["Map placement", "Haritada konumlandırma", "Auf der Karte platzieren", "Colocación en el mapa", "Posicionamento no mapa"],
  placeStart: ["Place start", "Başlangıcı yerleştir", "Start setzen", "Colocar inicio", "Posicionar início"],
  placeStop: ["Place stop", "Ara durak yerleştir", "Zwischenstopp setzen", "Colocar parada", "Posicionar parada"],
  placeDestination: ["Place destination", "Hedefi yerleştir", "Ziel setzen", "Colocar destino", "Posicionar destino"],
  chooseStart: ["Choose the start on the map or enter its coordinates in Route script.", "Başlangıcı haritadan seç veya koordinatlarını Rota betiği bölümüne gir.", "Wähle den Start auf der Karte oder gib seine Koordinaten im Routenskript ein.", "Elige el inicio en el mapa o introduce sus coordenadas en Script de ruta.", "Escolha o início no mapa ou insira suas coordenadas em Script da rota."],
  chooseStop: ["Choose a stop on the map or enter its coordinates in Route script.", "Ara durağı haritadan seç veya koordinatlarını Rota betiği bölümüne gir.", "Wähle einen Zwischenstopp auf der Karte oder gib seine Koordinaten im Routenskript ein.", "Elige una parada en el mapa o introduce sus coordenadas en Script de ruta.", "Escolha uma parada no mapa ou insira suas coordenadas em Script da rota."],
  chooseDestination: ["Choose the destination on the map or enter its coordinates in Route script.", "Hedefi haritadan seç veya koordinatlarını Rota betiği bölümüne gir.", "Wähle das Ziel auf der Karte oder gib seine Koordinaten im Routenskript ein.", "Elige el destino en el mapa o introduce sus coordenadas en Script de ruta.", "Escolha o destino no mapa ou insira suas coordenadas em Script da rota."],
  waypointActions: ["Waypoint actions", "Rota noktası işlemleri", "Wegpunktaktionen", "Acciones del punto de ruta", "Ações do ponto da rota"],
  startHere: ["Start here", "Buradan başla", "Hier starten", "Empezar aquí", "Começar aqui"],
  stopHere: ["Add stop here", "Buraya ara durak ekle", "Hier Zwischenstopp hinzufügen", "Añadir parada aquí", "Adicionar parada aqui"],
  endHere: ["End here", "Burada bitir", "Hier enden", "Terminar aquí", "Terminar aqui"],
  removeWaypoint: ["Remove waypoint", "Rota noktasını kaldır", "Wegpunkt entfernen", "Quitar punto de ruta", "Remover ponto da rota"],
  closeWaypointActions: ["Close waypoint actions", "Rota noktası işlemlerini kapat", "Wegpunktaktionen schließen", "Cerrar acciones del punto de ruta", "Fechar ações do ponto da rota"],
  mapLabel: ["Positions in region {region}, focused on {name}", "{region} bölgesindeki konumlar, odak {name}", "Positionen in Region {region}, mit Fokus auf {name}", "Posiciones en la región {region}, con foco en {name}", "Posições na região {region}, com foco em {name}"],
  trainingRadius: ["Training radius", "Antrenman yarıçapı", "Trainingsradius", "Radio de entrenamiento", "Raio de treinamento"],
  memberRadius: ["Training radius of {name} · {radius}", "{name} karakterinin antrenman yarıçapı · {radius}", "Trainingsradius von {name} · {radius}", "Radio de entrenamiento de {name} · {radius}", "Raio de treinamento de {name} · {radius}"],
  trainingDestinationRadius: ["Training radius at destination · {radius}", "Hedefteki antrenman yarıçapı · {radius}", "Trainingsradius am Ziel · {radius}", "Radio de entrenamiento en el destino · {radius}", "Raio de treinamento no destino · {radius}"],
  destinationPoint: ["Route destination", "Rota hedefi", "Routenziel", "Destino de la ruta", "Destino da rota"],
  routeLeg: ["Route leg from line {line}", "{line}. satırdan başlayan rota bölümü", "Routenabschnitt ab Zeile {line}", "Tramo de ruta desde la línea {line}", "Trecho da rota a partir da linha {line}"],
  plannedLeg: ["Route leg {number}", "Rota bölümü {number}", "Routenabschnitt {number}", "Tramo de ruta {number}", "Trecho da rota {number}"],
  routeArea: ["View route area", "Rota alanını görüntüle", "Routengebiet anzeigen", "Ver zona de la ruta", "Ver área da rota"],
  routeCaveLeg: ["{area} · Leg {leg} · Z {height}", "{area} · Bölüm {leg} · Z {height}",
    "{area} · Abschnitt {leg} · Z {height}", "{area} · Tramo {leg} · Z {height}", "{area} · Trecho {leg} · Z {height}"],
  reporterArea: ["Character’s area", "Karakterin alanı", "Gebiet der Figur", "Zona del personaje", "Área do personagem"],
  outdoorArea: ["Outdoors", "Açık dünya", "Außenwelt", "Exterior", "Exterior"],
  routeAreaPreview: ["Route preview", "Rota önizlemesi", "Routenvorschau", "Vista previa de la ruta", "Prévia da rota"],
  walkOnPortal: ["Walk-on portal", "Üzerine yürüyerek girilen geçit", "Portal zum Durchlaufen", "Portal a pie", "Portal a pé"],
  walkOnPortalAt: ["Walk-on portal · {name} · {point}", "Üzerine yürüyerek girilen geçit · {name} · {point}",
    "Portal zum Durchlaufen · {name} · {point}", "Portal a pie · {name} · {point}", "Portal a pé · {name} · {point}"],
  portalLanding: ["Portal arrival · {name} · {point}", "Geçit varışı · {name} · {point}", "Portalankunft · {name} · {point}",
    "Llegada del portal · {name} · {point}", "Chegada do portal · {name} · {point}"],
  scriptLine: ["Line {line}", "Satır {line}", "Zeile {line}", "Línea {line}", "Linha {line}"],
  start: ["Start", "Başlangıç", "Start", "Inicio", "Início"],
  destination: ["Destination", "Hedef", "Ziel", "Destino", "Destino"],
  stop: ["Stop {number}", "Ara durak {number}", "Zwischenstopp {number}", "Parada {number}", "Parada {number}"],
  layers: ["Layers", "Katmanlar", "Ebenen", "Capas", "Camadas"],
  partyPositions: ["Party positions", "Grup konumları", "Gruppenpositionen", "Posiciones del grupo", "Posições do grupo"],
  names: ["Character names", "Karakter adları", "Charakternamen", "Nombres de personajes", "Nomes dos personagens"],
  party: ["Party members", "Grup üyeleri", "Gruppenmitglieder", "Miembros del grupo", "Membros do grupo"],
  players: ["Nearby players", "Yakındaki oyuncular", "Spieler in der Nähe", "Jugadores cercanos", "Jogadores próximos"],
  monsters: ["Monsters", "Canavarlar", "Monster", "Monstruos", "Monstros"],
  npcs: ["NPCs", "NPC'ler", "NSCs", "PNJ", "NPCs"],
  actorPosition: ["{layer} · {name} · {point}", "{layer} · {name} · {point}", "{layer} · {name} · {point}",
    "{layer} · {name} · {point}", "{layer} · {name} · {point}"],
  enhancedDropPosition: ["{layer} · {name} +{plus} · {point}", "{layer} · {name} +{plus} · {point}",
    "{layer} · {name} +{plus} · {point}", "{layer} · {name} +{plus} · {point}", "{layer} · {name} +{plus} · {point}"],
  unavailable: ["Unavailable", "Kullanılamıyor", "Nicht verfügbar", "No disponible", "Indisponível"],
  characters: ["Characters", "Karakterler", "Charaktere", "Personajes", "Personagens"],
  west: ["West", "Batı", "West", "Oeste", "Oeste"],
  north: ["North", "Kuzey", "Nord", "Norte", "Norte"],
  south: ["South", "Güney", "Süd", "Sur", "Sul"],
  east: ["East", "Doğu", "Ost", "Este", "Leste"],
  pan: ["Pan toward {direction}", "{direction} yönüne kaydır", "Karte in Richtung {direction} verschieben", "Desplazar el mapa hacia {direction}", "Deslocar o mapa em direção a {direction}"],
  centerGrid: ["Center {point} · Grid {step} units", "Merkez {point} · Izgara aralığı {step} birim", "Mitte {point} · Rasterabstand {step} Einheiten", "Centro {point} · Cuadrícula de {step} unidades", "Centro {point} · Grade de {step} unidades"],
  trainingCenter: ["Training center", "Antrenman merkezi", "Trainingsmittelpunkt", "Centro de entrenamiento", "Centro de treinamento"],
  radius: ["Radius", "Yarıçap", "Radius", "Radio", "Raio"],
} satisfies Record<string, Translation>;

export const mapRadarCopy = {
  radar: ["Radar", "Radar", "Radar", "Radar", "Radar"],
  source: ["Radar source", "Radar kaynağı", "Radarquelle", "Fuente del radar", "Fonte do radar"],
  focus: ["Focused character", "Odaktaki karakter", "Ausgewählte Figur", "Personaje enfocado", "Personagem em foco"],
  loading: ["Loading group observations…", "Grup gözlemleri yükleniyor…", "Gruppenbeobachtungen werden geladen…", "Cargando observaciones del grupo…", "Carregando observações do grupo…"],
  empty: ["No recent group reports in this region.", "Bu bölgede güncel grup raporu yok.", "Keine aktuellen Gruppenmeldungen in dieser Region.", "No hay informes recientes del grupo en esta región.", "Sem relatórios recentes do grupo nesta região."],
  recent: ["Reporting characters ({count})", "Rapor gönderen karakterler ({count})", "Meldende Figuren ({count})",
    "Personajes que informan ({count})", "Personagens que enviam dados ({count})"],
  limited: ["Older reports are omitted.", "Daha eski raporlar gösterilmiyor.", "Ältere Meldungen werden ausgeblendet.",
    "Se omiten los informes más antiguos.", "Os relatórios mais antigos foram omitidos."],
  reportedBy: ["Reported by {name}", "Raporlayan: {name}", "Gemeldet von {name}", "Informado por {name}", "Informado por {name}"],
  estimated: ["Estimated position", "Tahmini konum", "Geschätzte Position", "Posición estimada", "Posição estimada"],
  sample: ["Request live radar", "Canlı radar iste", "Live-Radar anfordern", "Solicitar radar en directo", "Solicitar radar ao vivo"],
  unavailable: ["Live radar is unavailable for this source.", "Bu kaynak için canlı radar kullanılamıyor.", "Für diese Quelle ist kein Live-Radar verfügbar.", "Esta fuente no ofrece radar en directo.", "O radar ao vivo está indisponível para esta fonte."],
} satisfies Record<string, Translation>;

export const mapEventCopy = {
  filter: ["Deaths and drops", "Ölümler ve düşen eşyalar", "Tode und Beute", "Muertes y botín", "Mortes e espólios"],
  deaths: ["Deaths", "Ölümler", "Tode", "Muertes", "Mortes"],
  rares: ["Rares", "Nadir eşyalar", "Seltene Beute", "Botín raro", "Espólios raros"],
  equipment: ["Equipment", "Ekipman", "Ausrüstung", "Equipo", "Equipamento"],
  last: ["Last", "Son", "Zeitraum", "Últimas", "Últimas"],
  hours: ["{number} h", "{number} sa.", "{number} Std.", "{number} h", "{number} h"],
  death: ["Death", "Ölüm", "Tod", "Muerte", "Morte"],
  rare_drop: ["Rare drop", "Nadir eşya düştü", "Seltene Beute", "Botín raro", "Espólio raro"],
  drop: ["Equipment drop", "Ekipman düştü", "Ausrüstungsbeute", "Botín de equipo", "Espólio de equipamento"],
  loading: ["Loading map events…", "Harita olayları yükleniyor…", "Kartenereignisse werden geladen…", "Cargando eventos del mapa…", "Carregando eventos do mapa…"],
  count: ["Map events ({number})", "Harita olayları ({number})", "Kartenereignisse ({number})", "Eventos del mapa ({number})", "Eventos do mapa ({number})"],
  empty: ["No matching events with reported positions in this region.", "Bu bölgede konumu bildirilen eşleşen olay yok.", "Keine passenden Ereignisse mit gemeldeter Position in dieser Region.", "No hay eventos coincidentes con posición registrada en esta región.", "Nenhum evento correspondente com posição registrada nesta região."],
  limited: ["Showing the newest {limit} matching events. Narrow the filters to see fewer results.", "Eşleşen en yeni {limit} olay gösteriliyor. Daha az sonuç için filtreleri daralt.", "Die neuesten {limit} passenden Ereignisse werden angezeigt. Grenze die Filter für weniger Ergebnisse ein.", "Se muestran los {limit} eventos coincidentes más recientes. Ajusta los filtros para reducir los resultados.", "Exibindo os {limit} eventos correspondentes mais recentes. Refine os filtros para ver menos resultados."],
} satisfies Record<string, Translation>;

export function mapPointFormatter(locale: Locale, withHeight = false) {
  const format = new Intl.NumberFormat(locale, { maximumFractionDigits: withHeight ? 2 : 1 });
  return ({ x, y, z }: { x: number; y: number; z?: number | null }) =>
    `X ${format.format(x)} · Y ${format.format(y)}${withHeight && z != null ? ` · Z ${format.format(z)}` : ""}`;
}

export function mapActorPositionLabel(locale: Locale, values: { layer: string; name: string; point: string }, plus?: number) {
  const t = copyFor(mapCopy, locale);
  return plus ? t("enhancedDropPosition", { ...values, plus: plus.toLocaleString(locale) }) : t("actorPosition", values);
}

export function mapWaypointLabel(id: string, index: number, locale: Locale) {
  const t = copyFor(mapCopy, locale);
  if (id === "start" || id === "destination") return t(id);
  return t("stop", { number: index.toLocaleString(locale) });
}
