import { copyFor, type Locale, type Translation } from "./locale.ts";
import { historyCopy } from "./history-copy.ts";
import { notesCopy } from "./notes-copy.ts";

export const deathRecapCopy = {
  title: ["Death recap", "Ölüm özeti", "Todesrückblick", "Resumen de muerte", "Resumo da morte"],
  recapFor: ["Death recap for {name}", "{name} için ölüm özeti", "Todesrückblick für {name}", "Resumen de muerte de {name}", "Resumo da morte de {name}"],
  description: [
    "Observed damage and HP in the {seconds} seconds before death.",
    "Ölümden önceki {seconds} saniyede gözlenen hasar ve can.",
    "Beobachteter Schaden und LP in den {seconds} Sekunden vor dem Tod.",
    "Daño y PV observados durante los {seconds} segundos anteriores a la muerte.",
    "Dano e PV observados nos {seconds} segundos antes da morte.",
  ],
  loading: ["Loading recap…", "Özet yükleniyor…", "Rückblick wird geladen…", "Cargando resumen…", "Carregando resumo…"],
  hits: ["Incoming hits", "Alınan darbeler", "Eingehende Treffer", "Golpes recibidos", "Golpes recebidos"],
  noHits: ["No incoming hits were captured.", "Alınan darbe kaydedilmedi.", "Es wurden keine eingehenden Treffer erfasst.", "No se registraron golpes recibidos.", "Nenhum golpe recebido foi registrado."],
  time: historyCopy.when,
  attacker: ["Attacker", "Saldıran", "Angreifer", "Atacante", "Atacante"],
  unknown: ["Unknown attacker", "Bilinmeyen saldıran", "Unbekannter Angreifer", "Atacante desconocido", "Atacante desconhecido"],
  skill: ["Skill", "Beceri", "Fertigkeit", "Habilidad", "Habilidade"],
  skillId: ["Skill {id}", "Beceri {id}", "Fertigkeit {id}", "Habilidad {id}", "Habilidade {id}"],
  damage: ["Damage", "Hasar", "Schaden", "Daño", "Dano"],
  fatal: ["Fatal hit", "Ölümcül darbe", "Tödlicher Treffer", "Golpe mortal", "Golpe fatal"],
  hp: ["Health (HP)", "Can (HP)", "Lebenspunkte (LP)", "Puntos de vida (PV)", "Pontos de vida (PV)"],
  maximumHealth: [
    "Maximum HP: {health}", "Azami can: {health}", "Maximale LP: {health}",
    "PV máximos: {health}", "PV máximos: {health}",
  ],
  noHealth: ["No HP readings were captured.", "Can ölçümü kaydedilmedi.", "Es wurden keine LP-Messwerte erfasst.", "No se registraron lecturas de PV.", "Nenhuma medição de PV foi registrada."],
  buffs: ["Buffs at death", "Ölüm anındaki güçlendirmeler", "Buffs beim Tod", "Beneficios activos al morir", "Bônus ativos ao morrer"],
  noBuffs: ["No active buffs.", "Etkin güçlendirme yok.", "Keine aktiven Buffs.", "No había beneficios activos.", "Nenhum bônus ativo."],
  buffsUnavailable: ["Buff readings unavailable.", "Güçlendirme verisi kullanılamıyor.", "Buff-Daten nicht verfügbar.", "Datos de beneficios no disponibles.", "Dados de bônus indisponíveis."],
  potions: ["Recovery potions", "Yenilenme iksirleri", "Regenerationstränke", "Pociones de recuperación", "Poções de recuperação"],
  noPotions: [
    "No recovery potion was observed during this window.",
    "Bu süre içinde yenilenme iksiri kullanımı görülmedi.",
    "In diesem Zeitraum wurde kein Regenerationstrank beobachtet.",
    "No se observó el uso de pociones de recuperación durante este periodo.",
    "Nenhum uso de poção de recuperação foi observado nesse período.",
  ],
  potionsUnavailable: [
    "Potion observations are unavailable for this window.",
    "Bu süreye ait iksir gözlemleri kullanılamıyor.",
    "Für diesen Zeitraum sind keine Trankbeobachtungen verfügbar.",
    "No hay datos de pociones disponibles para este periodo.",
    "Os dados de poções desse período estão indisponíveis.",
  ],
  hpPotion: ["HP potion", "Can iksiri", "LP-Trank", "Poción de PV", "Poção de PV"],
  mpPotion: ["MP potion", "Mana iksiri", "MP-Trank", "Poción de PM", "Poção de PM"],
  vigorPotion: ["Vigor potion", "Dinçlik iksiri", "Vitalitätstrank", "Poción de vigor", "Poção de vigor"],
  player: ["Player", "Oyuncu", "Spieler", "Jugador", "Jogador"],
  murdererFatalHit: [
    "The fatal hit came from a player in murderer status.",
    "Ölümcül darbe katil durumundaki bir oyuncudan geldi.",
    "Der tödliche Treffer kam von einem Spieler mit Mörderstatus.",
    "El golpe mortal provino de un jugador en estado de asesino.",
    "O golpe fatal veio de um jogador em estado de assassino.",
  ],
  strongMonsterFatalHit: [
    "The fatal hit came from a higher-rank or party monster.",
    "Ölümcül darbe daha yüksek rütbeli bir canavardan veya bir grup canavarından geldi.",
    "Der tödliche Treffer kam von einem Monster höheren Rangs oder einem Gruppenmonster.",
    "El golpe mortal provino de un monstruo de rango superior o de grupo.",
    "O golpe fatal veio de um monstro de categoria superior ou de grupo.",
  ],
  partyMonster: ["Party monster", "Grup canavarı", "Gruppenmonster", "Monstruo de grupo", "Monstro de grupo"],
  normal: ["Normal", "Normal", "Normal", "Normal", "Normal"],
  champion: ["Champion", "Şampiyon", "Champion", "Campeón", "Campeão"],
  giant: ["Giant", "Dev", "Riese", "Gigante", "Gigante"],
  titan: ["Titan", "Titan", "Titan", "Titán", "Titã"],
  strong: ["Strong", "Güçlü", "Stark", "Fuerte", "Forte"],
  elite: ["Elite", "Elit", "Elite", "Élite", "Elite"],
  unique: ["Unique", "Benzersiz", "Einzigartig", "Único", "Único"],
  atDeath: ["At death", "Ölüm anı", "Beim Tod", "Al morir", "Ao morrer"],
  before: ["{seconds} s before death", "Ölümden {seconds} sn. önce", "{seconds} s vor dem Tod", "{seconds} s antes de morir", "{seconds} s antes da morte"],
  seconds: ["{seconds} s", "{seconds} sn.", "{seconds} s", "{seconds} s", "{seconds} s"],
  close: notesCopy.close,
} satisfies Record<string, Translation>;

type MonsterRank = "normal" | "champion" | "giant" | "titan" | "strong" | "elite" | "unique";
// phBot get_monsters().type for the supported vSRO recap. Unmapped bytes stay unknown.
const monsterTypes: Readonly<Partial<Record<number, readonly [rank: MonsterRank, party: boolean]>>> = {
  0: ["normal", false],
  1: ["champion", false],
  4: ["giant", false],
  5: ["titan", false],
  6: ["strong", false],
  7: ["elite", false],
  8: ["unique", false],
  16: ["normal", true],
  17: ["champion", true],
  20: ["giant", true],
};

export function recapMonsterLabels(nativeType: number | null, locale: Locale) {
  const type = nativeType === null ? undefined : monsterTypes[nativeType];
  if (!type) return [];
  const t = copyFor(deathRecapCopy, locale);
  const [rank, party] = type;
  return party ? [t(rank), t("partyMonster")] : [t(rank)];
}

type RecapThreatHit = {
  fatal: boolean;
  attacker: { kind: "player" | "monster"; native_rank: number | null } | null;
};

export function recapThreatHint(hits: readonly RecapThreatHit[], fatalPvp?: number) {
  const fatal = hits.filter((hit) => hit.fatal);
  if (fatal.length !== 1 || fatal[0].attacker == null) return undefined;
  const attacker = fatal[0].attacker;
  if (attacker.kind === "player") return fatalPvp === 2 ? "murdererFatalHit" : undefined;
  const type = attacker.native_rank === null ? undefined : monsterTypes[attacker.native_rank];
  if (type && (type[0] !== "normal" || type[1])) return "strongMonsterFatalHit";
}

export function recapAge(beforeMs: number, locale: Locale) {
  const t = copyFor(deathRecapCopy, locale);
  return beforeMs === 0 ? t("atDeath") : t("before", { seconds: (beforeMs / 1000).toLocaleString(locale) });
}
