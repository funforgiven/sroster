import type { Locale, Translation } from "./locale";

export const equipmentStatCopy = {
  physical_attack: ["Physical attack", "Fiziksel saldırı", "Physischer Angriff", "Ataque físico", "Ataque físico"],
  magical_attack: ["Magical attack", "Büyü saldırısı", "Magischer Angriff", "Ataque mágico", "Ataque mágico"],
  physical_defense: ["Physical defense", "Fiziksel savunma", "Physische Verteidigung", "Defensa física", "Defesa física"],
  magical_defense: ["Magical defense", "Büyü savunması", "Magische Verteidigung", "Defensa mágica", "Defesa mágica"],
  physical_reinforcement: ["Physical reinforcement", "Fiziksel güçlendirme", "Physische Verstärkung", "Refuerzo físico", "Reforço físico"],
  magical_reinforcement: ["Magical reinforcement", "Büyü güçlendirmesi", "Magische Verstärkung", "Refuerzo mágico", "Reforço mágico"],
  physical_absorption: ["Physical absorption", "Fiziksel soğurma", "Physische Absorption", "Absorción física", "Absorção física"],
  magical_absorption: ["Magical absorption", "Büyü soğurması", "Magische Absorption", "Absorción mágica", "Absorção mágica"],
  attack_rate: ["Attack rate", "İsabet oranı", "Trefferrate", "Tasa de ataque", "Taxa de ataque"],
  parry_rate: ["Parry rate", "Savuşturma oranı", "Parierrate", "Tasa de parada", "Taxa de aparo"],
  block_rate: ["Block rate", "Blok oranı", "Blockrate", "Tasa de bloqueo", "Taxa de bloqueio"],
  critical: ["Critical", "Kritik", "Kritisch", "Crítico", "Crítico"],
  durability_capacity: ["Durability capacity", "Azami dayanıklılık", "Maximale Haltbarkeit", "Durabilidad máxima", "Durabilidade máxima"],
  attack_distance: ["Attack distance", "Saldırı mesafesi", "Angriffsreichweite", "Distancia de ataque", "Alcance de ataque"],
} satisfies Record<string, Translation>;

type EquipmentStat = keyof typeof equipmentStatCopy;
type Bounds = [number, number];
export type EquipmentRanges = Partial<Record<EquipmentStat, Bounds>>;
export type BaseEquipmentStats = EquipmentRanges;
export type EquipmentRolls = Partial<Record<EquipmentStat, number>>;
export const equipmentStatKeys = Object.keys(equipmentStatCopy) as EquipmentStat[];

const units: Partial<Record<EquipmentStat, string>> = {
  physical_reinforcement: " %", magical_reinforcement: " %",
  physical_absorption: " %", magical_absorption: " %", attack_distance: " m",
};

export function equipmentRange(stat: EquipmentStat, [low, high]: Bounds, locale: Locale) {
  const format = new Intl.NumberFormat(locale, { maximumFractionDigits: 4 });
  const first = format.format(low);
  const last = format.format(high);
  return `${first === last ? first : `${first}–${last}`}${units[stat] ?? ""}`;
}

export function sameEquipmentStats(a?: EquipmentRanges, b?: EquipmentRanges) {
  return equipmentStatKeys.every((key) => a?.[key]?.[0] === b?.[key]?.[0] && a?.[key]?.[1] === b?.[key]?.[1]);
}

export function formattedEquipmentRolls(rolls: EquipmentRolls | undefined, locale: Locale) {
  if (!rolls) return [];
  const format = new Intl.NumberFormat(locale, { style: "percent" });
  return equipmentStatKeys.flatMap((key) => {
    const percent = rolls[key];
    return percent === undefined ? [] : [{ key, percent: format.format(percent / 100) }];
  });
}

export function formattedEquipmentInstance(rolls: EquipmentRolls | undefined, stats: EquipmentRanges | undefined, locale: Locale) {
  return formattedEquipmentRolls(rolls, locale).map(({ key, percent }) => {
    const bounds = stats?.[key];
    return { key, value: bounds ? `${equipmentRange(key, bounds, locale)} (+${percent})` : percent };
  });
}
