import { copyFor, type Locale, type Translation } from "./locale.ts";

export const permissionCopy = {
  run_bot: ["Run the bot", "Botu çalıştır", "Bot steuern", "Controlar el bot", "Controlar o bot"],
  training_area: ["Training area", "Antrenman alanı", "Trainingsgebiet", "Zona de entrenamiento", "Área de treino"],
  attack: ["Attack", "Saldırı", "Angriff", "Ataque", "Ataque"],
  protection: ["Protection", "Koruma", "Schutz", "Protección", "Proteção"],
  town: ["Town", "Şehir", "Stadt", "Ciudad", "Cidade"],
  pick_filter: ["Pick filter", "Toplama filtresi", "Aufhebefilter", "Filtro de recogida", "Filtro de coleta"],
  conditions: ["Conditions", "Koşullar", "Bedingungen", "Condiciones", "Condições"],
  notifications: ["phBot notifications", "phBot bildirimleri", "phBot-Benachrichtigungen", "Notificaciones de phBot", "Notificações do phBot"],
  social: ["Party, union, guild and academy", "Grup, birlik, lonca ve akademi", "Gruppe, Union, Gilde und Akademie", "Grupo, unión, gremio y academia", "Grupo, união, guilda e academia"],
  economy_settings: ["Stall, trade, masteries and quests", "Tezgâh, ticaret, ustalıklar ve görevler", "Stand, Handel, Meisterschaften und Quests", "Puesto, comercio, maestrías y misiones", "Banca, comércio, maestrias e missões"],
  other_settings: ["Other phBot settings", "Diğer phBot ayarları", "Weitere phBot-Einstellungen", "Otros ajustes de phBot", "Outras configurações do phBot"],
  use_items: ["Use items", "Eşya kullan", "Items verwenden", "Usar objetos", "Usar itens"],
} satisfies Record<string, Translation>;

export type GrantPermission = keyof typeof permissionCopy;
export const permissionChoices = Object.keys(permissionCopy) as GrantPermission[];

export const grantPresets = {
  read: [],
  operator: ["run_bot", "training_area"],
  settings: permissionChoices.filter((key) => key !== "use_items"),
  play: [],
  custom: [],
  training: ["training_area"],
} satisfies Record<string, GrantPermission[]>;

export type GrantPreset = keyof typeof grantPresets;
export const presetChoices = Object.keys(grantPresets) as GrantPreset[];

export const presetCopy = {
  read: ["Read only", "Salt okunur", "Nur lesen", "Solo lectura", "Somente leitura"],
  operator: ["Operator", "Operatör", "Bot-Steuerung", "Operador", "Operador"],
  settings: ["Settings", "Ayarlar", "Einstellungen", "Ajustes", "Configurações"],
  play: ["Full gameplay", "Tam oyun erişimi", "Voller Spielzugriff", "Control de juego completo", "Controle de jogo completo"],
  custom: ["Custom", "Özel", "Benutzerdefiniert", "Personalizado", "Personalizado"],
  training: ["Training area only", "Yalnızca antrenman alanı", "Nur Trainingsgebiet", "Solo zona de entrenamiento", "Apenas área de treino"],
} satisfies Record<GrantPreset, Translation>;

export function grantAccessLabel(locale: Locale, access: "read" | "play", permissions: readonly GrantPermission[] = []) {
  const label = copyFor(presetCopy, locale);
  if (access === "play") return label("play");
  for (const preset of ["read", "training", "operator", "settings"] as const) {
    const choice: readonly GrantPermission[] = grantPresets[preset];
    if (permissions.length === choice.length && choice.every((key) => permissions.includes(key))) {
      return label(preset);
    }
  }
  return label("custom");
}

export function grantPermissionSummary(locale: Locale, permissions: readonly GrantPermission[] = []) {
  const label = copyFor(permissionCopy, locale);
  const selected = permissionChoices.filter((key) => permissions.includes(key)).map((key) => label(key));
  return new Intl.ListFormat(locale).format(selected);
}

export function canPerform(
  character: { access?: unknown; permissions?: readonly GrantPermission[] },
  permission: GrantPermission,
) {
  return character.access === "owner" || character.access === "play" || character.permissions?.includes(permission) === true;
}
