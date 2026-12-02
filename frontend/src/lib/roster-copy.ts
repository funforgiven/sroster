import type { Translation } from "./locale";

export const rosterCopy = {
  loadingReports: ["Loading character reports…", "Karakter raporları yükleniyor…", "Charakterberichte werden geladen…", "Cargando informes de personajes…", "Carregando relatórios de personagens…"],
  onlineCount: ["{online} of {total} online", "{total} karakterden {online} tanesi çevrimiçi", "{online} von {total} online", "{online} de {total} en línea", "{online} de {total} online"],
  averageRate: ["Average {rate} XP/min", "Ortalama {rate} TP/dk", "Durchschnitt: {rate} EP/min", "Media: {rate} EXP/min", "Média: {rate} EXP/min"],
  trainingArea: ["Training area · {areas}", "Antrenman alanı · {areas}", "Trainingsgebiet · {areas}", "Zona de entrenamiento · {areas}", "Área de treino · {areas}"],
  trainingAreas: ["Training areas · {areas}", "Antrenman alanları · {areas}", "Trainingsgebiete · {areas}", "Zonas de entrenamiento · {areas}", "Áreas de treino · {areas}"],
  nearbyMonsters: ["Nearby monsters · {names}", "Yakındaki canavarlar · {names}", "Monster in der Nähe · {names}", "Monstruos cercanos · {names}", "Monstros próximos · {names}"],
  waiting: ["Waiting for character reports", "Karakter raporları bekleniyor", "Warte auf Charakterberichte", "Esperando informes de personajes", "Aguardando relatórios de personagens"],
  welcome: ["Create an installation credential, save it in the Sroster publisher, then enter the game in phBot. The roster shows reports from the last 24 hours.", "Bir kurulum kimlik bilgisi oluştur, Sroster eklentisine kaydet ve phBot ile oyuna gir. Listede son 24 saatin raporları görünür.", "Erstelle einen Installationsschlüssel, speichere ihn im Sroster-Plugin und betritt dann das Spiel über phBot. Die Liste zeigt Berichte der letzten 24 Stunden.", "Crea una credencial de instalación, guárdala en el complemento de Sroster y entra al juego en phBot. La lista muestra informes de las últimas 24 horas.", "Crie uma credencial de instalação, salve-a no plugin do Sroster e entre no jogo pelo phBot. A lista exibe relatórios das últimas 24 horas."],
  installations: ["Open Installations", "Kurulumları aç", "Installationen öffnen", "Abrir instalaciones", "Abrir instalações"],
  loadingLayout: ["Loading dashboard layout…", "Panel düzeni yükleniyor…", "Dashboard-Layout wird geladen…", "Cargando diseño del panel…", "Carregando layout do painel…"],
  loadingToday: ["Loading today’s totals…", "Bugünün toplamları yükleniyor…", "Heutige Summen werden geladen…", "Cargando totales de hoy…", "Carregando totais de hoje…"],
  characters: ["Characters", "Karakterler", "Charaktere", "Personajes", "Personagens"],
  livePanel: ["Live panel", "Canlı panel", "Live-Bereich", "Panel en directo", "Painel ao vivo"],
  loadingMap: ["Loading map…", "Harita yükleniyor…", "Karte wird geladen…", "Cargando mapa…", "Carregando mapa…"],
  loadingActivity: ["Loading activity…", "Etkinlikler yükleniyor…", "Aktivität wird geladen…", "Cargando actividad…", "Carregando atividade…"],
} satisfies Record<string, Translation>;
