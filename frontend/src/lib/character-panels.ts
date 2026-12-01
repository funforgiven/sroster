import type { Translation } from "./locale";

export const characterPanels = {
  overview: ["Overview", "Genel bakış", "Übersicht", "Resumen", "Visão geral"],
  statistics: ["Statistics", "İstatistikler", "Statistik", "Estadísticas", "Estatísticas"],
  map: ["Map & 3D", "Harita ve 3B", "Karte & 3D", "Mapa y 3D", "Mapa e 3D"],
  inventory: ["Inventory", "Envanter", "Inventar", "Inventario", "Inventário"],
  chat: ["Chat", "Sohbet", "Chat", "Chat", "Chat"],
  training: ["Training area", "Antrenman alanı", "Trainingsgebiet", "Zona de entrenamiento", "Área de treino"],
  attack: ["Attack", "Saldırı", "Angriff", "Ataque", "Ataque"],
  protection: ["Protection", "Koruma", "Schutz", "Protección", "Proteção"],
  town: ["Town", "Şehir", "Stadt", "Ciudad", "Cidade"],
  "pick-filter": ["Pick filter", "Toplama filtresi", "Aufhebefilter", "Filtro de recogida", "Filtro de coleta"],
  conditions: ["Conditions", "Koşullar", "Bedingungen", "Condiciones", "Condições"],
  "auto-configure": ["Auto configure", "Otomatik yapılandırma", "Automatische Konfiguration", "Configuración automática", "Configuração automática"],
  notifications: ["Notifications", "Bildirimler", "Benachrichtigungen", "Notificaciones", "Notificações"],
  party: ["Party", "Grup", "Gruppe", "Grupo", "Grupo"],
  "union-party": ["Union party", "Birlik grubu", "Unionsgruppe", "Grupo de la unión", "Grupo da união"],
  players: ["Players", "Oyuncular", "Spieler", "Jugadores", "Jogadores"],
  guild: ["Guild", "Lonca", "Gilde", "Gremio", "Guilda"],
  academy: ["Academy", "Akademi", "Akademie", "Academia", "Academia"],
  "guild-storage": ["Guild storage", "Lonca deposu", "Gildenlager", "Almacén del gremio", "Armazém da guilda"],
  sharing: ["Sharing", "Paylaşım", "Freigaben", "Acceso compartido", "Compartilhamento"],
  stall: ["Stall", "Tezgâh", "Verkaufsstand", "Puesto de venta", "Barraca"],
  trade: ["Trade", "Ticaret", "Handel", "Comercio", "Comércio"],
  alchemy: ["Alchemy", "Simya", "Alchemie", "Alquimia", "Alquimia"],
  masteries: ["Masteries", "Ustalıklar", "Meisterschaften", "Maestrías", "Maestrias"],
  quest: ["Quest", "Görev", "Quest", "Misión", "Missão"],
  pet: ["Pet", "Evcil hayvan", "Begleiter", "Mascota", "Mascote"],
} satisfies Record<string, Translation>;

export type CharacterPanel = keyof typeof characterPanels;
export type CharacterSection = "Monitor" | "Bot" | "Social" | "Economy";
export const characterGroups: ReadonlyArray<{
  label: CharacterSection;
  panels: readonly CharacterPanel[];
}> = [
  { label: "Monitor", panels: ["overview", "statistics", "map", "inventory", "chat"] },
  { label: "Bot", panels: ["training", "attack", "protection", "town", "pick-filter", "conditions", "auto-configure", "notifications"] },
  { label: "Social", panels: ["party", "union-party", "players", "guild", "academy", "guild-storage", "sharing"] },
  { label: "Economy", panels: ["stall", "trade", "alchemy", "masteries", "quest", "pet"] },
];

export const simplePanels: readonly CharacterPanel[] = [
  "overview", "statistics", "map", "inventory", "training",
];

export function parseCharacterPanel(value: unknown): CharacterPanel | undefined {
  return typeof value === "string" && Object.hasOwn(characterPanels, value)
    ? value as CharacterPanel
    : undefined;
}

export function canOpenPanel(panel: CharacterPanel, owner: boolean) {
  return owner || (panel !== "chat" && panel !== "sharing");
}

export function selectedCharacterPanel(panel: CharacterPanel | undefined, owner: boolean): CharacterPanel {
  return panel && canOpenPanel(panel, owner) ? panel : "overview";
}

export function simpleCharacterPanels(panel: CharacterPanel, owner: boolean): readonly CharacterPanel[] {
  const active = selectedCharacterPanel(panel, owner);
  return simplePanels.includes(active) ? simplePanels : [...simplePanels, active];
}
