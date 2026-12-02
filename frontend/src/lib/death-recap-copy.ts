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
  noHealth: ["No HP readings were captured.", "Can ölçümü kaydedilmedi.", "Es wurden keine LP-Messwerte erfasst.", "No se registraron lecturas de PV.", "Nenhuma medição de PV foi registrada."],
  buffs: ["Buffs at death", "Ölüm anındaki güçlendirmeler", "Buffs beim Tod", "Beneficios activos al morir", "Bônus ativos ao morrer"],
  noBuffs: ["No active buffs.", "Etkin güçlendirme yok.", "Keine aktiven Buffs.", "No había beneficios activos.", "Nenhum bônus ativo."],
  buffsUnavailable: ["Buff readings unavailable.", "Güçlendirme verisi kullanılamıyor.", "Buff-Daten nicht verfügbar.", "Datos de beneficios no disponibles.", "Dados de bônus indisponíveis."],
  atDeath: ["At death", "Ölüm anı", "Beim Tod", "Al morir", "Ao morrer"],
  before: ["{seconds} s before death", "Ölümden {seconds} sn. önce", "{seconds} s vor dem Tod", "{seconds} s antes de morir", "{seconds} s antes da morte"],
  seconds: ["{seconds} s", "{seconds} sn.", "{seconds} s", "{seconds} s", "{seconds} s"],
  close: notesCopy.close,
} satisfies Record<string, Translation>;

export function recapAge(beforeMs: number, locale: Locale) {
  const t = copyFor(deathRecapCopy, locale);
  return beforeMs === 0 ? t("atDeath") : t("before", { seconds: (beforeMs / 1000).toLocaleString(locale) });
}
