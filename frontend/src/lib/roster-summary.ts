import type { Character } from "./api";
import type { Translation } from "./locale";

export const returnReasons = ["plugin", "dashboard", "schedule", "party_return", "party_repair",
  "party_supplies", "party_inventory", "party_regroup", "party_upgrade", "party_quest", "native"] as const;
export type TownReturn = { at: number; reason: string; detail?: string };
export function returnReason(reason: string) {
  return returnReasons.find((key) => key === reason) ?? "unknownReason";
}
const activityLabels: Readonly<Record<string, "running" | "stopped" | "attack" | "pick" | "buffs">> = {
  botting: "running", stopped: "stopped", "botting (attack)": "attack", "botting (pick)": "pick", "botting (buffs)": "buffs",
};
export function activityLabel(status: string) {
  const key = status.trim().toLowerCase().replace(/\s*\(\s*/g, " (").replace(/\s*\)/g, ")");
  return Object.hasOwn(activityLabels, key) ? activityLabels[key] : undefined;
}
export type DropChoice = { server: string; locale: number | null; model: number; label: string | null };
export type DropObservation = Omit<DropChoice, "server"> & { count: number };
export type DropMode = "rare" | "pick_filter" | "pick_filter_rare" | "all" | "selected";
export type DropPeriod = "run" | "24h";
export type TownReturns = {
  returns: Record<string, TownReturn | null>;
  drops?: Record<string, DropObservation[]>;
  drop_counts?: Record<string, number | null>;
  drop_mode?: DropMode;
  drop_period?: DropPeriod;
};
export const defaultMetrics = ["next_level", "training_area", "last_return", "bot_activity", "uninterrupted", "drops_24h"] as const;
export const summaryMetrics = [...defaultMetrics, "free_slots", "gold"] as const;
export type SummaryMetric = typeof summaryMetrics[number];
export type SummaryPreferences = {
  revision: number; view: "summary" | "table"; visible: SummaryMetric[]; drop_items: DropChoice[] | null;
  drop_mode: DropMode; drop_period: DropPeriod;
};
export const dropSources = [
  ["rare", "rareItems"], ["pick_filter", "filterItems"], ["all", "allItems"], ["selected", "selectedItems"],
] as const;
const pickupLabels = {
  rare: "rareCount", pick_filter: "filterCount", pick_filter_rare: "rareFilterCount", all: "allCount", selected: "selectedCount",
} as const satisfies Record<DropMode, string>;

export function pickupMetricLabel(t: (key: keyof typeof rosterSummaryCopy, params?: Record<string, string>) => string,
  count: Pick<TownReturns, "drop_mode" | "drop_period">) {
  const items = t(pickupLabels[count.drop_mode ?? "all"]);
  return t(count.drop_period === "run" ? "countThisRun" : "countLast24h", { items });
}
export const dropKey = (item: DropChoice) => JSON.stringify([item.server, item.locale, item.model]);

export function dropChoices(members: readonly Character[], drops: TownReturns["drops"],
  selected: readonly DropChoice[], catalog: readonly DropChoice[]) {
  const options = new Map<string, DropChoice>();
  function add(item: DropChoice) {
    const key = dropKey(item);
    if (!options.has(key) || item.label) options.set(key, item);
  }
  for (const item of selected) add(item);
  for (const member of members) {
    const locale = typeof member.game_locale === "number" ? member.game_locale : null;
    for (const item of member.inventory ?? []) {
      if (item.model) add({ server: member.server, locale, model: item.model, label: item.name });
    }
    for (const item of drops?.[member.id] ?? []) {
      add({ server: member.server, locale: item.locale, model: item.model, label: item.label });
    }
  }
  for (const item of catalog) add(item);
  return [...options.values()];
}

export const rosterSummaryCopy = {
  summary: ["Summary", "Özet", "Übersicht", "Resumen", "Resumo"],
  table: ["Table", "Tablo", "Tabelle", "Tabla", "Tabela"],
  view: ["Roster view", "Kadro görünümü", "Kaderansicht", "Vista de la lista", "Visualização da lista"],
  groupPresence: ["{online}/{total} online", "{online}/{total} çevrimiçi", "{online}/{total} online", "{online}/{total} en línea", "{online}/{total} online"],
  level: ["Level {level}", "Seviye {level}", "Stufe {level}", "Nivel {level}", "Nível {level}"],
  next_level: ["Level-up estimate", "Seviye tahmini", "Aufstieg in ca.", "Subida estimada", "Próximo nível (est.)"],
  last_return: ["Last town return", "Şehre son dönüş", "Letzte Stadtrückkehr", "Último regreso a la ciudad", "Último retorno à cidade"],
  noReturn: ["No return recorded", "Kayıtlı dönüş yok", "Keine Rückkehr erfasst", "Sin regresos registrados", "Nenhum retorno registrado"],
  unavailable: ["Unavailable", "Kullanılamıyor", "Nicht verfügbar", "No disponible", "Indisponível"],
  training_area: ["Training area", "Antrenman alanı", "Trainingsgebiet", "Zona de entrenamiento", "Área de treino"],
  bot_activity: ["Bot activity", "Bot etkinliği", "Bot-Aktivität", "Actividad del bot", "Atividade do bot"],
  uninterrupted: ["Uninterrupted botting", "Kesintisiz bot süresi", "Ununterbrochene Laufzeit", "Tiempo de bot sin interrupción", "Tempo de bot sem interrupção"],
  drops_24h: ["Pickup count", "Toplanan eşya sayısı", "Anzahl aufgehobener Gegenstände", "Cantidad de objetos recogidos", "Quantidade de itens coletados"],
  rareCount: ["Rare pickups", "Toplanan nadir eşyalar", "Seltene Funde", "Objetos raros recogidos", "Itens raros coletados"],
  filterCount: ["Pickups (phBot filter)", "phBot filtresine uyan eşyalar", "Funde laut phBot-Filter", "Recogidas según el filtro de phBot", "Coletas pelo filtro do phBot"],
  rareFilterCount: ["Rare pickups (phBot filter)", "phBot filtresine uyan nadir eşyalar", "Seltene Funde laut phBot-Filter", "Objetos raros según el filtro de phBot", "Itens raros pelo filtro do phBot"],
  allCount: ["All pickups", "Tüm toplanan eşyalar", "Alle Funde", "Todos los objetos recogidos", "Todos os itens coletados"],
  selectedCount: ["Selected pickups", "Seçilen eşyalardan toplananlar", "Ausgewählte Funde", "Objetos seleccionados recogidos", "Itens selecionados coletados"],
  countThisRun: ["{items} · this run", "{items} · bu oturum", "{items} · aktueller Lauf", "{items} · sesión actual", "{items} · sessão atual"],
  countLast24h: ["{items} · 24h", "{items} · 24 sa.", "{items} · 24 Std.", "{items} · 24 h", "{items} · 24 h"],
  gold: ["Gold", "Altın", "Gold", "Oro", "Ouro"],
  free_slots: ["Free bag slots", "Çantadaki boş yuvalar", "Freie Taschenplätze", "Espacios libres en la bolsa", "Espaços livres na bolsa"],
  running: ["Botting", "Bot çalışıyor", "Bot läuft", "Bot en marcha", "Bot em execução"],
  attack: ["Botting (attack)", "Bot çalışıyor (saldırı)", "Bot läuft (Angriff)", "Bot en marcha (ataque)", "Bot em execução (ataque)"],
  pick: ["Botting (pickup)", "Bot çalışıyor (eşya toplama)", "Bot läuft (Aufheben)", "Bot en marcha (recogida)", "Bot em execução (coleta)"],
  buffs: ["Botting (buffs)", "Bot çalışıyor (güçlendirme)", "Bot läuft (Buffs)", "Bot en marcha (mejoras)", "Bot em execução (bônus)"],
  stopped: ["Stopped", "Durduruldu", "Angehalten", "Detenido", "Parado"],
  loadingSettings: ["Loading roster settings…", "Kadro ayarları yükleniyor…", "Kadereinstellungen werden geladen…", "Cargando los ajustes de la lista…", "Carregando as configurações da lista…"],
  configure: ["Customize summary", "Özeti özelleştir", "Übersicht anpassen", "Personalizar resumen", "Personalizar resumo"],
  metrics: ["Visible metrics", "Gösterilen bilgiler", "Sichtbare Werte", "Datos visibles", "Dados visíveis"],
  counted: ["Items to count", "Sayılacak eşyalar", "Zu zählende Gegenstände", "Objetos que contar", "Itens a contar"],
  rareItems: ["Rare pickups only", "Yalnızca nadir eşyalar", "Nur seltene Funde", "Solo objetos raros", "Somente itens raros"],
  filterItems: ["Use each character’s phBot pickup filter", "Her karakterin phBot toplama filtresini kullan", "Den phBot-Aufhebefilter jedes Charakters verwenden", "Usar el filtro de recogida de phBot de cada personaje", "Usar o filtro de coleta do phBot de cada personagem"],
  filterRareOnly: ["Count only rare matches", "Filtreye uyan eşyalardan yalnızca nadir olanları say", "Nur seltene Treffer zählen", "Contar solo las coincidencias raras", "Contar somente itens raros que passam pelo filtro"],
  filterHelp: ["Uses the current character and pet pickup rules. The count is unavailable until phBot reports the filter.", "Karakterin ve evcil hayvanının güncel toplama kuralları kullanılır. phBot filtreyi bildirene kadar sayı gösterilemez.", "Verwendet die aktuellen Aufheberegeln für Charakter und Begleiter. Die Anzahl ist verfügbar, sobald phBot den Filter meldet.", "Usa las reglas de recogida actuales del personaje y su mascota. El recuento estará disponible cuando phBot envíe el filtro.", "Usa as regras de coleta atuais do personagem e do mascote. A contagem fica disponível quando o phBot envia o filtro."],
  period: ["Count pickups from", "Sayım dönemi", "Zeitraum der Zählung", "Período de recuento", "Período da contagem"],
  run: ["Current uninterrupted run", "Mevcut kesintisiz bot oturumu", "Aktueller ununterbrochener Botlauf", "Sesión actual sin interrupciones", "Sessão atual sem interrupções"],
  last24h: ["Last 24 hours", "Son 24 saat", "Letzte 24 Stunden", "Últimas 24 horas", "Últimas 24 horas"],
  runHelp: ["A town return starts a new count.", "Şehre dönüşte sayım yeniden başlar.", "Nach jeder Stadtrückkehr beginnt die Zählung erneut.", "El recuento vuelve a empezar al regresar a la ciudad.", "A contagem recomeça ao voltar à cidade."],
  allItems: ["All pickups", "Tüm toplanan eşyalar", "Alle aufgehobenen Gegenstände", "Todos los objetos recogidos", "Todos os itens coletados"],
  selectedItems: ["Selected items", "Seçilen eşyalar", "Ausgewählte Gegenstände", "Objetos seleccionados", "Itens selecionados"],
  catalog: ["Search this character’s item catalog", "Bu karakterin eşya kataloğunda ara", "Gegenstandskatalog dieses Charakters durchsuchen", "Buscar en el catálogo de este personaje", "Buscar no catálogo deste personagem"],
  search: ["Search by item name or model ID", "Eşya adı veya model kimliğiyle ara", "Nach Gegenstandsname oder Modell-ID suchen", "Buscar por nombre o ID de modelo", "Buscar por nome ou ID do modelo"],
  searchToAdd: ["Search to add items to your list.", "Listene eşya eklemek için arama yap.", "Suche nach Gegenständen, um sie deiner Liste hinzuzufügen.", "Busca objetos para añadirlos a tu lista.", "Pesquise itens para adicionar à sua lista."],
  catalogWaiting: ["Waiting for the phBot item catalog.", "phBot eşya kataloğu bekleniyor.", "Warte auf den phBot-Gegenstandskatalog.", "Esperando el catálogo de objetos de phBot.", "Aguardando o catálogo de itens do phBot."],
  catalogUnavailable: ["This character’s phBot item catalog is unavailable.", "Bu karakterin phBot eşya kataloğu kullanılamıyor.", "Der phBot-Gegenstandskatalog dieses Charakters ist nicht verfügbar.", "El catálogo de objetos de phBot de este personaje no está disponible.", "O catálogo de itens do phBot deste personagem está indisponível."],
  previous: ["Previous matches", "Önceki sonuçlar", "Vorherige Treffer", "Resultados anteriores", "Resultados anteriores"],
  maxItems: ["You can select up to {count} items.", "En fazla {count} eşya seçebilirsin.", "Du kannst bis zu {count} Gegenstände auswählen.", "Puedes seleccionar hasta {count} objetos.", "Você pode selecionar até {count} itens."],
  noItems: ["No matching items", "Eşleşen eşya yok", "Keine passenden Gegenstände", "Ningún objeto coincide", "Nenhum item correspondente"],
  item: ["Model {id}", "Model {id}", "Modell {id}", "Modelo {id}", "Modelo {id}"],
  unknownLocale: ["Game locale unrecorded", "Oyun sürümü kaydedilmemiş", "Spielregion nicht erfasst", "Región de juego sin registrar", "Região do jogo não registrada"],
  locale: ["Game locale {id}", "Oyun sürümü {id}", "Spielregion {id}", "Región de juego {id}", "Região do jogo {id}"],
  more: ["More matches", "Daha fazla sonuç", "Weitere Treffer", "Más resultados", "Mais resultados"],
  cancel: ["Cancel", "İptal", "Abbrechen", "Cancelar", "Cancelar"],
  save: ["Save summary", "Özeti kaydet", "Übersicht speichern", "Guardar resumen", "Salvar resumo"],
  reset: ["Restore defaults", "Varsayılanlara dön", "Standard wiederherstellen", "Restablecer valores", "Restaurar padrão"],
  changed: ["Settings changed in another session. Reopen to edit the latest version.", "Ayarlar başka bir oturumda değişti. Güncel sürümü düzenlemek için yeniden aç.", "Die Einstellungen wurden in einer anderen Sitzung geändert. Öffne sie erneut, um die aktuelle Version zu bearbeiten.", "La configuración cambió en otra sesión. Vuelve a abrirla para editar la versión actual.", "As configurações mudaram em outra sessão. Reabra para editar a versão atual."],
  party_return: ["Coordinated party return", "Toplu grup dönüşü", "Gemeinsame Gruppenrückkehr", "Regreso coordinado del grupo", "Retorno coordenado do grupo"],
  party_repair: ["Party return for repairs", "Onarım için toplu dönüş", "Gruppenrückkehr zur Reparatur", "Regreso del grupo para reparar", "Retorno do grupo para reparos"],
  party_supplies: ["Party return for supplies", "İkmal için toplu dönüş", "Gruppenrückkehr für Vorräte", "Regreso del grupo por suministros", "Retorno do grupo para reabastecer"],
  party_inventory: ["Party return to empty bags", "Çantaları boşaltmak için toplu dönüş", "Gruppenrückkehr zum Leeren der Taschen", "Regreso del grupo para vaciar las bolsas", "Retorno do grupo para esvaziar as bolsas"],
  party_regroup: ["Party regroup", "Grup yeniden toplanıyor", "Gruppe sammelt sich", "Reagrupación del grupo", "Reagrupamento do grupo"],
  party_upgrade: ["Party return for upgrades", "Yükseltme için toplu dönüş", "Gruppenrückkehr für Verbesserungen", "Regreso del grupo para mejoras", "Retorno do grupo para melhorias"],
  party_quest: ["Party return for a quest", "Görev için toplu dönüş", "Gruppenrückkehr für eine Quest", "Regreso del grupo por una misión", "Retorno do grupo para missão"],
  native: ["phBot return", "phBot dönüşü", "phBot-Rückkehr", "Regreso de phBot", "Retorno do phBot"],
  unknownReason: ["Reason unavailable", "Dönüş nedeni bilinmiyor", "Grund nicht verfügbar", "Motivo no disponible", "Motivo indisponível"],
  plugin: ["Plugin requested return", "Eklenti dönüş istedi", "Plugin forderte Rückkehr an", "El complemento solicitó el regreso", "O plugin solicitou o retorno"],
  dashboard: ["Dashboard command", "Panel komutu", "Dashboard-Befehl", "Comando del panel", "Comando do painel"],
  schedule: ["Scheduled return", "Zamanlanmış dönüş", "Geplante Rückkehr", "Regreso programado", "Retorno agendado"],
} satisfies Record<string, Translation>;

export function levelEtaMinutes(character: Pick<Character, "online"> & { level_eta_seconds?: unknown }) {
  const seconds = character.level_eta_seconds;
  return character.online && typeof seconds === "number" && Number.isFinite(seconds) && seconds >= 0
    ? Math.ceil(seconds / 60) : undefined;
}

export function rosterCampPoint(x: unknown, y: unknown, z: unknown) {
  if (typeof x !== "number" || typeof y !== "number" || !Number.isFinite(x) || !Number.isFinite(y)) return;
  return { x, y, z: typeof z === "number" && Number.isFinite(z) ? z : undefined };
}
