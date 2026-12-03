import type { Character } from "./api";
import type { Translation } from "./locale";

export type TownReturn = { at: number; reason: "plugin" | "dashboard" | "schedule" };
export type TownReturns = { returns: Record<string, TownReturn | null> };

export const rosterSummaryCopy = {
  summary: ["Summary", "Özet", "Übersicht", "Resumen", "Resumo"],
  table: ["Table", "Tablo", "Tabelle", "Tabla", "Tabela"],
  view: ["Roster view", "Kadro görünümü", "Kaderansicht", "Vista de la lista", "Visualização da lista"],
  groupPresence: ["{online}/{total} online", "{online}/{total} çevrimiçi", "{online}/{total} online", "{online}/{total} en línea", "{online}/{total} online"],
  level: ["Level {level}", "Seviye {level}", "Stufe {level}", "Nivel {level}", "Nível {level}"],
  nextLevel: ["Level-up estimate", "Seviye tahmini", "Aufstieg in ca.", "Subida estimada", "Próximo nível (est.)"],
  lastReturn: ["Last town return", "Şehre son dönüş", "Letzte Stadtrückkehr", "Último regreso a la ciudad", "Último retorno à cidade"],
  noReturn: ["No recent return", "Yakın zamanda dönüş yok", "Keine kürzliche Rückkehr", "Sin regreso reciente", "Sem retorno recente"],
  unavailable: ["Unavailable", "Kullanılamıyor", "Nicht verfügbar", "No disponible", "Indisponível"],
  training: ["Training area", "Antrenman alanı", "Trainingsgebiet", "Zona de entrenamiento", "Área de treino"],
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
