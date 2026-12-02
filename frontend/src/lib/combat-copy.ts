import { historyCopy } from "./history-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";

export const combatCopy = {
  dps: ["DPS", "DPS", "DPS", "DPS", "DPS"],
  combatStatistics: ["Combat statistics", "Savaş istatistikleri", "Kampfstatistik", "Estadísticas de combate", "Estatísticas de combate"],
  view: ["View combat statistics", "Savaş istatistiklerini görüntüle", "Kampfstatistik anzeigen", "Ver estadísticas de combate", "Ver estatísticas de combate"],
  directDamage: ["Direct damage observed", "Gözlemlenen doğrudan hasar", "Beobachteter direkter Schaden", "Daño directo observado", "Dano direto observado"],
  loading: ["Loading combat statistics…", "Savaş istatistikleri yükleniyor…", "Kampfstatistik wird geladen…", "Cargando estadísticas de combate…", "Carregando estatísticas de combate…"],
  disabled: ["Combat reporting is unavailable for this character.", "Bu karakter için savaş raporları kullanılamıyor.", "Für diesen Charakter sind keine Kampfberichte verfügbar.", "Los informes de combate no están disponibles para este personaje.", "Os relatórios de combate não estão disponíveis para este personagem."],
  awaiting: ["Waiting for a current combat report.", "Güncel savaş raporu bekleniyor.", "Warten auf einen aktuellen Kampfbericht.", "Esperando un informe de combate actualizado.", "Aguardando um relatório de combate atualizado."],
  archiveOnly: ["Live combat data is unavailable. Completed combat history is still available.", "Canlı savaş verileri kullanılamıyor. Tamamlanan karşılaşmaların geçmişi hâlâ görülebilir.", "Live-Kampfdaten sind nicht verfügbar. Der Verlauf abgeschlossener Kämpfe ist weiterhin verfügbar.", "Los datos de combate en directo no están disponibles. Puedes seguir consultando el historial de combates completados.", "Os dados de combate ao vivo estão indisponíveis. O histórico dos combates concluídos continua disponível."],
  empty: ["No direct hits have been observed.", "Henüz doğrudan isabet gözlemlenmedi.", "Bisher wurden keine direkten Treffer beobachtet.", "Aún no se han observado impactos directos.", "Ainda não foram observados acertos diretos."],
  encounters: ["Recent monster encounters", "Son canavar karşılaşmaları", "Letzte Monsterbegegnungen", "Encuentros recientes con monstruos", "Encontros recentes com monstros"],
  encounterViews: ["Encounter views", "Karşılaşma görünümleri", "Ansichten der Begegnungen", "Vistas de encuentros", "Visualizações de encontros"],
  recent: ["Recent fights", "Son karşılaşmalar", "Letzte Kämpfe", "Combates recientes", "Combates recentes"],
  encounterHistory: ["Encounter history", "Karşılaşma geçmişi", "Verlauf der Begegnungen", "Historial de encuentros", "Histórico de encontros"],
  lastFights: ["Last five fights", "Son beş karşılaşma", "Letzte fünf Kämpfe", "Últimos cinco combates", "Últimos cinco combates"],
  activeEncounters: ["Observed active encounters", "Gözlemlenen aktif karşılaşmalar", "Beobachtete laufende Kämpfe", "Encuentros activos observados", "Encontros ativos observados"],
  monsterTotals: ["Monsters", "Canavarlar", "Monster", "Monstruos", "Monstros"],
  completedFights: ["Completed fights", "Tamamlanan karşılaşmalar", "Abgeschlossene Kämpfe", "Combates completados", "Combates concluídos"],
  noCompletedEncounters: ["No completed encounters yet.", "Henüz biten karşılaşma yok.", "Noch keine Begegnungen abgeschlossen.", "Aún no hay encuentros completados.", "Ainda não há encontros concluídos."],
  noMonsterTotals: ["No monster totals yet.", "Henüz canavar toplamı yok.", "Noch keine Summen pro Monster.", "Aún no hay totales por monstruo.", "Ainda não há totais por monstro."],
  newer: historyCopy.newer,
  older: historyCopy.older,
  previous: ["Previous", "Önceki", "Zurück", "Anterior", "Anterior"],
  next: ["Next", "Sonraki", "Weiter", "Siguiente", "Próximo"],
  noEncounters: ["No monster encounters could be shown for the observed hits.", "Gözlemlenen isabetler için gösterilebilecek canavar karşılaşması yok.", "Zu den beobachteten Treffern können keine Monsterbegegnungen angezeigt werden.", "No se pueden mostrar encuentros con monstruos para los impactos observados.", "Não há encontros com monstros para exibir para os acertos observados."],
  coverage: ["Hits without a matched monster: {unmatched}. Hits outside the recent list: {omitted}.", "Canavarla eşleştirilemeyen isabetler: {unmatched}. Son listeye dahil olmayan isabetler: {omitted}.", "Treffer ohne zugeordnetes Monster: {unmatched}. Treffer außerhalb der aktuellen Liste: {omitted}.", "Impactos sin monstruo identificado: {unmatched}. Impactos fuera de la lista reciente: {omitted}.", "Acertos sem monstro identificado: {unmatched}. Acertos fora da lista recente: {omitted}."],
  monster: ["Monster", "Canavar", "Monster", "Monstruo", "Monstro"],
  monsterModel: ["Monster model {model}", "Canavar modeli {model}", "Monstermodell {model}", "Modelo de monstruo {model}", "Modelo de monstro {model}"],
  hits: ["Hits", "İsabetler", "Treffer", "Impactos", "Acertos"],
  highestHit: ["Highest hit", "Tek isabette en yüksek hasar", "Höchster Trefferschaden", "Mayor daño de un impacto", "Maior dano em um acerto"],
  criticalHits: ["Critical hits", "Kritik isabetler", "Kritische Treffer", "Impactos críticos", "Acertos críticos"],
  blockedAttacks: ["Attacks blocked by targets", "Hedeflerin engellediği saldırılar", "Von Zielen geblockte Angriffe", "Ataques bloqueados por los objetivos", "Ataques bloqueados pelos alvos"],
  averageDirectDps: ["Average direct DPS", "Ortalama doğrudan DPS", "Durchschnittlicher direkter DPS", "DPS directo medio", "DPS direto médio"],
  recentDirectDps: ["Direct DPS over 10 seconds", "Son 10 saniyedeki doğrudan DPS", "Direkter DPS der letzten 10 Sekunden", "DPS directo en los últimos 10 segundos", "DPS direto nos últimos 10 segundos"],
  measuringDirectDps: ["Measuring…", "Ölçülüyor…", "Messung läuft…", "Midiendo…", "Medindo…"],
  selectedMonster: ["Selected monster", "Seçili canavar", "Ausgewähltes Monster", "Monstruo seleccionado", "Monstro selecionado"],
  noSelectedMonster: ["No selected monster in view.", "Görüş alanında seçili canavar yok.", "Kein ausgewähltes Monster in Sicht.", "No hay ningún monstruo seleccionado a la vista.", "Nenhum monstro selecionado à vista."],
  targetHp: ["HP {current} / {max}", "Can {current} / {max}", "LP {current} / {max}", "PV {current} / {max}", "PV {current} / {max}"],
  targetHpOnly: ["HP {current}", "Can {current}", "LP {current}", "PV {current}", "PV {current}"],
  targetHpUnavailable: ["Current HP unavailable.", "Mevcut can değeri kullanılamıyor.", "Aktuelle LP nicht verfügbar.", "Los PV actuales no están disponibles.", "Os PV atuais estão indisponíveis."],
  damage: ["Damage", "Hasar", "Schaden", "Daño", "Dano"],
  hitSpan: ["Time between first and last hit", "İlk ve son isabet arasındaki süre", "Zeit zwischen erstem und letztem Treffer", "Tiempo entre el primer y el último impacto", "Tempo entre o primeiro e o último acerto"],
  state: ["State", "Durum", "Status", "Estado", "Estado"],
  observed: ["In view", "Görüş alanında", "In Sicht", "A la vista", "À vista"],
  fatal_hit: ["Fatal hit observed", "Ölümcül isabet gözlemlendi", "Tödlicher Treffer beobachtet", "Impacto mortal observado", "Acerto fatal observado"],
  despawned: ["Despawned", "Sahneden kaldırıldı", "Aus der Szene entfernt", "Retirado de la escena", "Removido da cena"],
  left_view: ["Left view", "Görüş alanından çıktı", "Außer Sicht", "Fuera de la vista", "Saiu de vista"],
  model_changed: ["Monster identity changed", "Canavar kimliği değişti", "Monsteridentität geändert", "Cambió la identidad del monstruo", "A identidade do monstro mudou"],
  scene_changed: ["Scene changed", "Sahne değişti", "Szene gewechselt", "Cambió la escena", "A cena mudou"],
  login_changed: ["Game login changed", "Oyun oturumu değişti", "Spielsitzung gewechselt", "Cambió la sesión del juego", "A sessão do jogo mudou"],
} satisfies Record<string, Translation>;

export function combatModelLabel(name: string | null, model: number, locale: Locale) {
  return name ?? copyFor(combatCopy, locale)("monsterModel", { model: String(model) });
}

export function combatTargetHealth(hp: number | null, max: number | null, locale: Locale) {
  const t = copyFor(combatCopy, locale);
  if (hp === null) return t("targetHpUnavailable");
  const current = hp.toLocaleString(locale);
  return max === null ? t("targetHpOnly", { current }) : t("targetHp", { current, max: max.toLocaleString(locale) });
}
