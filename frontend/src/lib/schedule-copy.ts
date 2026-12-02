import { copyFor, type Locale, type Translation } from "./locale.ts";
import { shellCopy } from "./shell-copy.ts";

export const scheduleCopy = {
  title: shellCopy.schedules,
  intro: ["Start, stop, or send characters to town at set times.", "Karakterlerin botunu belirli saatlerde başlat, durdur veya karakterleri şehre gönder.", "Starte und stoppe Bots oder schicke Charaktere zu festen Zeiten in die Stadt.", "Inicia o detén bots, o envía personajes a la ciudad a horas programadas.", "Inicie ou pare bots, ou envie personagens à cidade em horários programados."],
  everyDay: ["Every day", "Her gün", "Jeden Tag", "Todos los días", "Todos os dias"],
  weekdays: ["Weekdays", "Hafta içi", "Werktags", "Días laborables", "Dias úteis"],
  weekends: ["Weekends", "Hafta sonu", "Wochenende", "Fines de semana", "Fins de semana"],
  custom: ["Custom", "Özel", "Benutzerdefiniert", "Personalizado", "Personalizado"],
  clock: ["Your time: {time} ({zone})", "Yerel saatin: {time} ({zone})", "Deine Zeit: {time} ({zone})", "Tu hora: {time} ({zone})", "Seu horário: {time} ({zone})"],
  loadingResults: ["Loading results…", "Sonuçlar yükleniyor…", "Ergebnisse werden geladen…", "Cargando resultados…", "Carregando resultados…"],
  noResults: ["No command results available for this run.", "Bu çalıştırma için komut sonucu yok.", "Für diesen Lauf sind keine Befehlsergebnisse verfügbar.", "No hay resultados de comandos para esta ejecución.", "Nenhum resultado de comando disponível para esta execução."],
  commandResults: ["Command results", "Komut sonuçları", "Befehlsergebnisse", "Resultados de comandos", "Resultados de comandos"],
  unknownAction: ["Unknown action", "Bilinmeyen işlem", "Unbekannte Aktion", "Acción desconocida", "Ação desconhecida"],
  removed: ["Schedule removed.", "Zamanlama kaldırıldı.", "Zeitplan entfernt.", "Programación eliminada.", "Agendamento removido."],
  paused: ["Schedule paused.", "Zamanlama duraklatıldı.", "Zeitplan pausiert.", "Programación pausada.", "Agendamento pausado."],
  resumed: ["Schedule resumed.", "Zamanlama sürdürüldü.", "Zeitplan fortgesetzt.", "Programación reanudada.", "Agendamento retomado."],
  updated: ["Schedule updated.", "Zamanlama güncellendi.", "Zeitplan aktualisiert.", "Programación actualizada.", "Agendamento atualizado."],
  added: ["Schedule added.", "Zamanlama eklendi.", "Zeitplan hinzugefügt.", "Programación añadida.", "Agendamento adicionado."],
  editSchedule: ["Edit schedule", "Zamanlamayı düzenle", "Zeitplan bearbeiten", "Editar programación", "Editar agendamento"],
  editChanged: ["This schedule changed. Select Edit in the list to review the current version.",
    "Bu zamanlama değişti. Güncel sürümü gözden geçirmek için listeden Düzenle’yi seç.",
    "Dieser Zeitplan wurde geändert. Wähle in der Liste Bearbeiten, um die aktuelle Version zu prüfen.",
    "Esta programación cambió. Selecciona Editar en la lista para revisar la versión actual.",
    "Este agendamento mudou. Selecione Editar na lista para revisar a versão atual."],
  newSchedule: ["New schedule", "Yeni zamanlama", "Neuer Zeitplan", "Nueva programación", "Novo agendamento"],
  who: ["Who", "Kim", "Wer", "Quién", "Quem"],
  chooseTarget: ["Choose a target", "Hedef seç", "Ziel auswählen", "Elige un destinatario", "Escolha um alvo"],
  everyOwned: ["Every owned character", "Sahip olduğun tüm karakterler", "Alle eigenen Charaktere", "Todos tus personajes", "Todos os seus personagens"],
  controlTarget: ["Choose a character you have permission to control.", "Kontrol etme iznin olan bir karakter seç.", "Wähle einen Charakter, den du steuern darfst.", "Elige un personaje que tengas permiso para controlar.", "Escolha um personagem que você tenha permissão para controlar."],
  reviewTarget: ["Select the current character again.", "Güncel karakteri tekrar seç.", "Wähle den aktuellen Charakter erneut aus.", "Vuelve a seleccionar el personaje actual.", "Selecione o personagem atual novamente."],
  what: ["What", "İşlem", "Aktion", "Acción", "Ação"],
  at: ["At", "Saat", "Uhrzeit", "A las", "Às"],
  hourFormat: ["24-hour time, HH:MM", "24 saat biçimi, HH:MM", "24-Stunden-Format, HH:MM", "Hora en formato de 24 horas, HH:MM", "Horário no formato de 24 horas, HH:MM"],
  invalidTime: ["Enter a time in 24-hour format, for example 18:30.", "24 saat biçiminde bir saat gir, örneğin 18:30.", "Gib eine Uhrzeit im 24-Stunden-Format ein, zum Beispiel 18:30.", "Introduce una hora en formato de 24 horas, por ejemplo 18:30.", "Informe um horário de 24 horas, por exemplo 18:30."],
  on: ["On", "Günler", "Tage", "Días", "Dias"],
  repeatDays: ["Repeat days", "Tekrar günleri", "Wiederholungstage", "Días de repetición", "Dias de repetição"],
  zone: ["Time zone", "Saat dilimi", "Zeitzone", "Zona horaria", "Fuso horário"],
  enabled: ["Enabled", "Etkin", "Aktiv", "Activado", "Ativado"],
  pausedState: ["Paused", "Duraklatıldı", "Pausiert", "En pausa", "Pausado"],
  timezoneUnavailable: ["Time zone unavailable", "Saat dilimi kullanılamıyor", "Zeitzone nicht verfügbar",
    "Zona horaria no disponible", "Fuso horário indisponível"],
  repairTimezone: ["Edit this schedule to choose a supported time zone.", "Desteklenen bir saat dilimi seçmek için bu zamanlamayı düzenle.",
    "Bearbeite diesen Zeitplan und wähle eine unterstützte Zeitzone.", "Edita esta programación y elige una zona horaria compatible.",
    "Edite este agendamento e escolha um fuso horário compatível."],
  saveChanges: ["Save changes", "Değişiklikleri kaydet", "Änderungen speichern", "Guardar cambios", "Salvar alterações"],
  addSchedule: ["Add schedule", "Zamanlama ekle", "Zeitplan hinzufügen", "Añadir programación", "Adicionar agendamento"],
  cancelEdit: ["Cancel edit", "Düzenlemeyi iptal et", "Bearbeitung abbrechen", "Cancelar edición", "Cancelar edição"],
  mySchedules: ["My schedules", "Zamanlamalarım", "Meine Zeitpläne", "Mis programaciones", "Meus agendamentos"],
  loading: ["Loading schedules…", "Zamanlamalar yükleniyor…", "Zeitpläne werden geladen…", "Cargando programaciones…", "Carregando agendamentos…"],
  empty: ["No schedules yet.", "Henüz zamanlama yok.", "Noch keine Zeitpläne.", "Aún no hay programaciones.", "Ainda não há agendamentos."],
  missingCharacter: ["Character unavailable", "Karakter kullanılamıyor", "Charakter nicht verfügbar", "Personaje no disponible", "Personagem indisponível"],
  runTime: ["{time} {days} · {zone}", "{days} saat {time} · {zone}", "{days} um {time} · {zone}", "{days} a las {time} · {zone}", "{days} às {time} · {zone}"],
  nextRun: ["Next run: {time}", "Sonraki çalıştırma: {time}", "Nächster Lauf: {time}", "Próxima ejecución: {time}", "Próxima execução: {time}"],
  previewLoading: ["Checking schedule…", "Zamanlama kontrol ediliyor…", "Zeitplan wird geprüft…", "Comprobando la programación…", "Verificando o agendamento…"],
  eligibleNow: ["{count} of {total} eligible now", "{total} karakterden {count} tanesi şu anda uygun", "{count} von {total} derzeit berechtigt",
    "{count} de {total} disponibles ahora", "{count} de {total} elegíveis agora"],
  notRun: ["Not run yet", "Henüz çalıştırılmadı", "Noch nicht ausgeführt", "Aún sin ejecutar", "Ainda não executado"],
  lastRun: ["Last run: {time}", "Son çalıştırma: {time}", "Letzter Lauf: {time}", "Última ejecución: {time}", "Última execução: {time}"],
  queued: ["Queued: {count}", "Kuyrukta: {count}", "Eingereiht: {count}", "En cola: {count}", "Na fila: {count}"],
  hideResults: ["Hide results", "Sonuçları gizle", "Ergebnisse ausblenden", "Ocultar resultados", "Ocultar resultados"],
  results: ["Results", "Sonuçlar", "Ergebnisse", "Resultados", "Resultados"],
  edit: ["Edit", "Düzenle", "Bearbeiten", "Editar", "Editar"],
  pause: ["Pause", "Duraklat", "Pausieren", "Pausar", "Pausar"],
  resume: ["Resume", "Sürdür", "Fortsetzen", "Reanudar", "Retomar"],
  remove: ["Remove", "Kaldır", "Entfernen", "Eliminar", "Remover"],
} satisfies Record<string, Translation>;

export const schedulePresets = {
  everyDay: [1, 2, 3, 4, 5, 6, 7],
  weekdays: [1, 2, 3, 4, 5],
  weekends: [6, 7],
} as const;

export type SchedulePreset = keyof typeof schedulePresets;
export const schedulePresetIds = Object.keys(schedulePresets) as SchedulePreset[];

export function schedulePreset(days: number[]): SchedulePreset | "custom" {
  return schedulePresetIds.find((key) => schedulePresets[key].join() === days.join()) ?? "custom";
}

export function weekdayName(day: number, locale: Locale, width: "short" | "long" = "short") {
  // 1 January 2024 was a Monday. Keep ISO weekdays independent of the device time zone.
  return new Intl.DateTimeFormat(locale, { weekday: width, timeZone: "UTC" }).format(Date.UTC(2024, 0, day));
}

export function scheduleRecurrence(days: number[], locale: Locale) {
  const preset = schedulePreset(days);
  return preset === "custom"
    ? new Intl.ListFormat(locale).format(days.map((day) => weekdayName(day, locale)))
    : copyFor(scheduleCopy, locale)(preset);
}

export const scheduleClockPattern = /^(?:[01][0-9]|2[0-3]):[0-5][0-9]$/;

export function scheduleClock(time: string, locale: Locale) {
  if (!scheduleClockPattern.test(time)) return time;
  const [hours, minutes] = time.split(":").map(Number);
  return new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit", timeZone: "UTC" })
    .format(Date.UTC(2024, 0, 1, hours, minutes));
}

export function scheduleOccurrence(
  at: number, timezone: string, locale: Locale, offsetSeconds?: number | null,
) {
  const format = {
    weekday: "short",
    hour: "2-digit",
    minute: "2-digit",
    month: "short",
    day: "numeric",
  } as const;
  if (offsetSeconds != null) {
    return new Intl.DateTimeFormat(locale, { ...format, timeZone: "UTC" }).format((at + offsetSeconds) * 1000);
  }
  try {
    return new Intl.DateTimeFormat(locale, { ...format, timeZone: timezone }).format(at * 1000);
  } catch (error) {
    if (!(error instanceof RangeError)) throw error;
    return new Intl.DateTimeFormat(locale, { ...format, timeZone: "UTC", timeZoneName: "short" }).format(at * 1000);
  }
}
