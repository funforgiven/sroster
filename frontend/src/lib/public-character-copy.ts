import { characterCopy } from "./character-copy.ts";
import { equipmentSlotCopy } from "./equipment-slot-copy.ts";
import { containerCopy, inventoryCopy } from "./inventory-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";

export const publicSectionCopy = {
  equipment: ["Equipment", "Ekipman", "Ausrüstung", "Equipo", "Equipamento"],
  worn: containerCopy.equipment,
  location: ["Location", "Konum", "Position", "Ubicación", "Localização"],
  inventory: inventoryCopy.inventory,
  activity: ["Activity", "Etkinlik", "Aktivität", "Actividad", "Atividade"],
} satisfies Record<string, Translation>;

export type PublicSection = keyof typeof publicSectionCopy;

export function isPublicSection(value: string): value is PublicSection {
  return Object.hasOwn(publicSectionCopy, value);
}

export const publicSectionHelp = {
  equipment: [
    "Weapon, off hand and lowest durability.", "Silah, sol el ve en düşük dayanıklılık.", "Waffe, Nebenhand und niedrigste Haltbarkeit.",
    "Arma, mano secundaria y durabilidad mínima.", "Arma, mão secundária e menor durabilidade.",
  ],
  worn: [
    "Worn items by slot, with enhancement and durability when reported.",
    "Yuvaya göre takılı eşyalar, varsa güçlendirme ve dayanıklılık bilgileri.",
    "Angelegte Gegenstände nach Platz, mit Verstärkung und Haltbarkeit, sofern gemeldet.",
    "Objetos equipados por espacio, con mejora y durabilidad si se han registrado.",
    "Itens equipados por espaço, com reforço e durabilidade quando informados.",
  ],
  location: [
    "Live zone and coordinates when available.", "Varsa anlık bölge ve koordinatlar.", "Aktuelles Gebiet und Koordinaten, sofern verfügbar.",
    "Zona y coordenadas en directo cuando estén disponibles.", "Região e coordenadas em tempo real, quando disponíveis.",
  ],
  inventory: [
    "Items in the carried bag.", "Çantada taşınan eşyalar.", "Gegenstände im mitgeführten Inventar.",
    "Objetos de la bolsa del personaje.", "Itens carregados na bolsa.",
  ],
  activity: [
    "Game status, EXP per minute and nearby monsters.", "Oyun durumu, dakika başına EXP ve yakındaki canavarlar.",
    "Spielstatus, EXP pro Minute und Monster in der Nähe.", "Estado en el juego, EXP por minuto y monstruos cercanos.",
    "Estado no jogo, EXP por minuto e monstros próximos.",
  ],
} satisfies Record<PublicSection, Translation>;

export const publicLinkCopy = {
  title: ["Public links", "Herkese açık bağlantılar", "Öffentliche Links", "Enlaces públicos", "Links públicos"],
  profile: ["Basic profile", "Temel profil", "Basisprofil", "Perfil básico", "Perfil básico"],
  profileHelp: [
    "Each link shows the character’s name, server, level and role when available.",
    "Her bağlantı karakterin adını, sunucusunu, seviyesini ve varsa rolünü gösterir.",
    "Jeder Link zeigt Name, Server, Stufe und, falls verfügbar, die Rolle des Charakters.",
    "Cada enlace muestra el nombre, servidor, nivel y, si está disponible, el rol del personaje.",
    "Cada link mostra o nome, servidor, nível e, quando disponível, a função do personagem.",
  ],
  edit: ["Edit public sections", "Herkese açık bölümleri düzenle", "Öffentliche Bereiche bearbeiten", "Editar secciones públicas", "Editar seções públicas"],
  visibleThrough: ["Visible through {label}", "{label} bağlantısından görülenler", "Über {label} sichtbar", "Visible a través de {label}", "Visível pelo link {label}"],
  revoked: ["Revoked", "İptal edildi", "Widerrufen", "Revocado", "Revogado"],
  revoke: ["Revoke link", "Bağlantıyı iptal et", "Link widerrufen", "Revocar enlace", "Revogar link"],
  label: ["Link name", "Bağlantı adı", "Linkname", "Nombre del enlace", "Nome do link"],
  include: ["Include with basic profile", "Temel profile dahil et", "Mit dem Basisprofil anzeigen", "Incluir en el perfil básico", "Incluir no perfil básico"],
  create: ["Create read-only link", "Salt okunur bağlantı oluştur", "Schreibgeschützten Link erstellen", "Crear enlace de solo lectura", "Criar link somente leitura"],
  created: [
    "Copy this link now. Anyone with it can read the selected sections.",
    "Bu bağlantıyı şimdi kopyala. Bağlantıya sahip herkes seçili bölümleri okuyabilir.",
    "Kopiere diesen Link jetzt. Wer ihn hat, kann die ausgewählten Bereiche lesen.",
    "Copia el enlace ahora. Quien lo tenga podrá leer las secciones seleccionadas.",
    "Copie o link agora. Quem tiver o link poderá ler as seções selecionadas.",
  ],
  copy: ["Copy link", "Bağlantıyı kopyala", "Link kopieren", "Copiar enlace", "Copiar link"],
  address: ["Share URL", "Paylaşım adresi", "Freigabeadresse", "Dirección para compartir", "Endereço de compartilhamento"],
  copySuccess: ["Link copied.", "Bağlantı kopyalandı.", "Link kopiert.", "Enlace copiado.", "Link copiado."],
  copyManually: [
    "Copy the selected address.", "Seçili adresi kopyala.", "Kopiere die markierte Adresse.",
    "Copia la dirección seleccionada.", "Copie o endereço selecionado.",
  ],
  hide: ["Hide link", "Bağlantıyı gizle", "Link ausblenden", "Ocultar enlace", "Ocultar link"],
  open: ["Open profile", "Profili aç", "Profil öffnen", "Abrir perfil", "Abrir perfil"],
  loading: ["Opening shared character…", "Paylaşılan karakter açılıyor…", "Geteilter Charakter wird geöffnet…", "Abriendo personaje compartido…", "Abrindo personagem compartilhado…"],
  unavailable: ["This sharing link is unavailable.", "Bu paylaşım bağlantısı kullanılamıyor.", "Diese Freigabe ist nicht verfügbar.", "El enlace compartido no está disponible.", "Este link de compartilhamento está indisponível."],
  shared: ["Shared character", "Paylaşılan karakter", "Geteilter Charakter", "Personaje compartido", "Personagem compartilhado"],
  level: ["Level {level}", "Seviye {level}", "Stufe {level}", "Nivel {level}", "Nível {level}"],
  emptySection: [
    "No data has been reported for this section.", "Bu bölüm için henüz veri bildirilmedi.",
    "Für diesen Bereich wurden noch keine Daten gemeldet.", "Todavía no hay datos registrados para esta sección.",
    "Ainda não há dados registrados para esta seção.",
  ],
  wornEmpty: [
    "No items are equipped.", "Takılı eşya yok.", "Es sind keine Gegenstände angelegt.",
    "No hay objetos equipados.", "Não há itens equipados.",
  ],
  emptyHand: ["Empty slot", "Boş yuva", "Leerer Platz", "Espacio vacío", "Espaço vazio"],
  online: ["Online", "Çevrimiçi", "Online", "En línea", "On-line"],
  offline: ["Offline", "Çevrimdışı", "Offline", "Sin conexión", "Off-line"],
  noMonsters: ["None reported", "Bildirilmedi", "Keine gemeldet", "Ninguno registrado", "Nenhum registrado"],
  monstersUnavailable: ["Monster data unavailable", "Canavar verisi kullanılamıyor", "Monsterdaten nicht verfügbar", "Datos de monstruos no disponibles", "Dados de monstros indisponíveis"],
} satisfies Record<string, Translation>;

export const publicFactCopy = {
  weapon: equipmentSlotCopy.weapon,
  shield: equipmentSlotCopy.offHand,
  durability: characterCopy.lowestDurability,
  zone: ["Zone", "Bölge", "Gebiet", "Zona", "Região"],
  x: ["X", "X", "X", "X", "X"],
  y: ["Y", "Y", "Y", "Y", "Y"],
  online: ["Game status", "Oyun durumu", "Spielstatus", "Estado en el juego", "Estado no jogo"],
  xp_rate: ["EXP/min", "EXP/dk", "EXP/Min.", "EXP/min", "EXP/min"],
  mobs: ["Nearby monsters", "Yakındaki canavarlar", "Monster in der Nähe", "Monstruos cercanos", "Monstros próximos"],
} satisfies Record<string, Translation>;

export const publicFacts = {
  equipment: ["weapon", "shield", "durability"],
  location: ["zone", "x", "y"],
  activity: ["online", "xp_rate", "mobs"],
} as const satisfies Record<Exclude<PublicSection, "inventory" | "worn">, readonly (keyof typeof publicFactCopy)[]>;

export function publicFactValue(key: keyof typeof publicFactCopy, value: unknown, locale: Locale): string | null {
  const t = copyFor(publicLinkCopy, locale);
  if (value === null && (key === "weapon" || key === "shield")) return t("emptyHand");
  switch (key) {
    case "online":
      return typeof value === "boolean" ? t(value ? "online" : "offline") : null;
    case "mobs":
      if (value === null) return t("monstersUnavailable");
      if (!Array.isArray(value) || !value.every((name) => typeof name === "string")) return null;
      return value.length ? new Intl.ListFormat(locale).format(value) : t("noMonsters");
    case "weapon":
    case "shield":
    case "zone":
      return typeof value === "string" && value ? value : null;
    default:
      return typeof value === "number" && Number.isFinite(value)
        ? value.toLocaleString(locale, { maximumFractionDigits: 1 })
        : null;
  }
}
