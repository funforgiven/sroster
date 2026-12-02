import { copyFor, type Locale, type Translation } from "./locale.ts";

const offHand = ["Off hand", "Sol el", "Nebenhand", "Mano secundaria", "Mão secundária"] satisfies Translation;

export const equipmentSlotCopy = {
  weapon: ["Weapon", "Silah", "Waffe", "Arma", "Arma"],
  weaponShort: ["Wpn", "Silah", "Waffe", "Arma", "Arma"],
  offHand,
  shield: offHand,
  offHandShort: ["Off hand", "Sol el", "Nebenh.", "Secund.", "Secund."],
  head: ["Head", "Baş", "Kopf", "Cabeza", "Cabeça"],
  chest: ["Chest", "Gövde", "Brust", "Pecho", "Torso"],
  legs: ["Legs", "Bacak", "Beine", "Piernas", "Pernas"],
  earrings: ["Earrings", "Küpeler", "Ohrringe", "Pendientes", "Brincos"],
  earringsShort: ["Ear", "Küpe", "Ohr", "Pend.", "Brinco"],
  leftRing: ["Ring (left)", "Yüzük (sol)", "Ring (links)", "Anillo izquierdo", "Anel esquerdo"],
  rightRing: ["Ring (right)", "Yüzük (sağ)", "Ring (rechts)", "Anillo derecho", "Anel direito"],
  ringShort: ["Ring", "Yüzük", "Ring", "Anillo", "Anel"],
  shoulders: ["Shoulders", "Omuzlar", "Schultern", "Hombros", "Ombros"],
  shouldersShort: ["Shld", "Omuz", "Schult.", "Homb.", "Omb."],
  hands: ["Hands", "Eller", "Hände", "Manos", "Mãos"],
  feet: ["Feet", "Ayaklar", "Füße", "Pies", "Pés"],
  necklace: ["Necklace", "Kolye", "Halskette", "Collar", "Colar"],
  necklaceShort: ["Neck", "Kolye", "Kette", "Collar", "Colar"],
  hat: ["Hat", "Şapka", "Hut", "Sombrero", "Chapéu"],
  dress: ["Dress", "Elbise", "Kleid", "Vestido", "Vestido"],
  attachment: ["Attachment", "Aksesuar", "Anstecker", "Accesorio", "Acessório"],
  flag: ["Flag", "Bayrak", "Flagge", "Bandera", "Bandeira"],
  spirit: ["Spirit", "Ruh", "Geist", "Espíritu", "Espírito"],
  spiritShort: ["Spr", "Ruh", "Geist", "Espír.", "Espír."],
  jobSuit: ["Job suit", "Meslek kıyafeti", "Berufskleidung", "Traje de profesión", "Traje de profissão"],
  jobShort: ["Job", "Meslek", "Beruf", "Prof.", "Prof."],
  equippedGear: ["Equipped gear", "Takılı ekipman", "Angelegte Ausrüstung", "Equipo puesto", "Equipamento equipado"],
  empty: ["Empty slot", "Boş yuva", "Leerer Platz", "Espacio vacío", "Espaço vazio"],
  emptySlot: ["{slot}: empty", "{slot}: boş", "{slot}: leer", "{slot}: vacío", "{slot}: vazio"],
  filledSlot: ["{slot}: {item}", "{slot}: {item}", "{slot}: {item}", "{slot}: {item}", "{slot}: {item}"],
  slotEnhancement: ["Enhancement {value}", "Güçlendirme {value}", "Verstärkung {value}", "Mejora {value}", "Melhoria {value}"],
  slotQuantity: ["Quantity {value}", "Miktar {value}", "Menge {value}", "Cantidad {value}", "Quantidade {value}"],
  containerPages: ["Container pages", "Envanter sayfaları", "Behälterseiten", "Páginas del contenedor", "Páginas do recipiente"],
  page: ["Page {number}", "Sayfa {number}", "Seite {number}", "Página {number}", "Página {number}"],
  slot: ["Slot {number}", "Yuva {number}", "Platz {number}", "Espacio {number}", "Espaço {number}"],
  count: ["Count", "Miktar", "Anzahl", "Recuento", "Contagem"],
  noItems: ["No items in this container.", "Bu envanter bölümünde eşya yok.", "Keine Gegenstände in diesem Behälter.", "No hay objetos en este contenedor.", "Nenhum item neste recipiente."],
} satisfies Record<string, Translation>;

export function equipmentHandValue(value: string | null | undefined, locale: Locale): string {
  return value === null ? copyFor(equipmentSlotCopy, locale)("empty") : value ?? "—";
}

export function equipmentSlotItemLabel(
  slot: string,
  item: { name: string; plus?: number | null; quantity?: number | null },
  locale: Locale,
): string {
  const t = copyFor(equipmentSlotCopy, locale);
  const parts = [t("filledSlot", { slot, item: item.name })];
  if (item.plus != null && item.plus > 0) {
    parts.push(t("slotEnhancement", { value: item.plus.toLocaleString(locale, { signDisplay: "always" }) }));
  }
  if (item.quantity != null) {
    parts.push(t("slotQuantity", { value: item.quantity.toLocaleString(locale) }));
  }
  return parts.join(". ");
}

export const equipmentTopSlots = [
  { slot: 6, label: "weapon", short: "weaponShort" },
  { slot: 7, label: "offHand", short: "offHandShort" },
] as const;

export const equipmentLeftSlots = [
  { slot: 0, label: "head", short: "head" },
  { slot: 1, label: "chest", short: "chest" },
  { slot: 4, label: "legs", short: "legs" },
  { slot: 9, label: "earrings", short: "earringsShort" },
  { slot: 11, label: "leftRing", short: "ringShort" },
] as const;

export const equipmentRightSlots = [
  { slot: 2, label: "shoulders", short: "shouldersShort" },
  { slot: 3, label: "hands", short: "hands" },
  { slot: 5, label: "feet", short: "feet" },
  { slot: 10, label: "necklace", short: "necklaceShort" },
  { slot: 12, label: "rightRing", short: "ringShort" },
] as const;
