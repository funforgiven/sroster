import type { AlchemyAction } from "./commands";
import { commandActionCopy, commandStatusCopy } from "./console-copy.ts";
import { eventDetailCopy, historyCopy } from "./history-copy.ts";
import type { HistoryEvent } from "./history-events";
import { inventoryCopy } from "./inventory-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";

export const alchemyModes = {
  Plus: ["Plus", "Artı basma", "Plus", "Mejora", "Aprimoramento"],
  Attribute: ["Attribute", "Nitelik", "Attribut", "Atributos", "Atributos"],
  Alchemic: ["Alchemic", "Sihirli taşlar", "Magiesteine", "Piedras mágicas", "Pedras mágicas"],
  Dismantle: ["Dismantle", "Parçalama", "Zerlegen", "Desmontaje", "Desmontagem"],
  Disjoint: ["Disjoint", "Ayrıştırma", "Aufspalten", "Separación", "Separação"],
  Upgrade: ["Upgrade", "Yükseltme", "Aufwerten", "Subir de grado", "Elevar grau"],
  "Job Blues": ["Job Blues", "Meslek mavi özellikleri", "Blaue Berufsboni", "Bonos azules de profesión", "Bônus azuis de profissão"],
} satisfies Record<string, Translation>;
export type AlchemyMode = keyof typeof alchemyModes;

export const alchemyGuidance = {
  Attribute: ["Use phBot to apply attribute stones and change an item’s stat percentages.", "Nitelik taşı kullanmak ve eşyanın istatistik yüzdelerini değiştirmek için phBot’u kullan.", "Verwende phBot, um Attributsteine anzuwenden und die Prozentwerte eines Gegenstands zu ändern.", "Usa phBot para aplicar piedras de atributo y cambiar los porcentajes de estadísticas de un objeto.", "Use o phBot para aplicar pedras de atributo e alterar os percentuais dos atributos de um item."],
  Alchemic: ["Use phBot to apply magic stones and change an item’s magic options.", "Sihirli taş kullanmak ve eşyanın sihirli özelliklerini değiştirmek için phBot’u kullan.", "Verwende phBot, um Magiesteine anzuwenden und die magischen Optionen eines Gegenstands zu ändern.", "Usa phBot para aplicar piedras mágicas y cambiar las opciones mágicas de un objeto.", "Use o phBot para aplicar pedras mágicas e alterar as opções mágicas de um item."],
  Dismantle: ["Dismantling destroys the selected item in exchange for materials. Review and dismantle items directly in phBot.", "Parçalama, malzeme karşılığında seçilen eşyayı yok eder. Eşyaları doğrudan phBot’ta incele ve parçala.", "Beim Zerlegen wird der ausgewählte Gegenstand zerstört. Dafür erhältst du Materialien. Prüfe und zerlege Gegenstände direkt in phBot.", "El desmontaje destruye el objeto seleccionado a cambio de materiales. Revisa y desmonta los objetos directamente en phBot.", "A desmontagem destrói o item selecionado em troca de materiais. Confira e desmonte os itens diretamente no phBot."],
  Disjoint: ["Use phBot to separate carried alchemy materials into elements.", "Çantadaki simya malzemelerini elementlerine ayırmak için phBot’u kullan.", "Verwende phBot, um mitgeführte Alchemiematerialien in Elemente aufzuspalten.", "Usa phBot para separar en elementos los materiales de alquimia del inventario.", "Use o phBot para separar em elementos os materiais de alquimia da bolsa."],
  Upgrade: ["Use phBot to upgrade eligible items.", "Uygun eşyaları yükseltmek için phBot’u kullan.", "Verwende phBot, um geeignete Gegenstände aufzuwerten.", "Usa phBot para subir de grado los objetos compatibles.", "Use o phBot para elevar o grau dos itens compatíveis."],
  "Job Blues": ["Use phBot to apply magic options to job equipment.", "Meslek ekipmanına sihirli özellik eklemek için phBot’u kullan.", "Verwende phBot, um magische Optionen auf Berufsausrüstung anzuwenden.", "Usa phBot para aplicar opciones mágicas al equipo de profesión.", "Use o phBot para aplicar opções mágicas ao equipamento de profissão."],
} satisfies Record<Exclude<AlchemyMode, "Plus">, Translation>;

export const alchemyThresholdCopy = {
  powder_from: ["Lucky powder / Proof", "Şans tozu / Proof", "Glückspulver / Proof", "Polvo de suerte / Proof", "Pó da sorte / Proof"],
  astral_from: ["Astral", "Astral", "Astral", "Astral", "Astral"],
  steady_from: ["Steady", "Steady", "Steady", "Steady", "Steady"],
  immortal_from: ["Immortal", "Immortal", "Immortal", "Immortal", "Immortal"],
  lucky_from: ["Lucky stone", "Şans taşı", "Glücksstein", "Piedra de suerte", "Pedra da sorte"],
} satisfies Record<string, Translation>;

export const alchemyCopy = {
  panels: ["Alchemy panels", "Simya panelleri", "Alchemiebereiche", "Paneles de alquimia", "Painéis de alquimia"],
  gear: ["Gear", "Ekipman", "Ausrüstung", "Equipo", "Equipamento"],
  history: historyCopy.history,
  gearMode: ["Gear mode", "Ekipman modu", "Ausrüstungsmodus", "Modo de equipo", "Modo de equipamento"],
  item: historyCopy.item,
  slot: inventoryCopy.slot,
  modelNumber: eventDetailCopy.model,
  slotNumber: eventDetailCopy.slot,
  unknownItem: historyCopy.unknownItem,
  waitingBag: ["Waiting for carried inventory", "Çanta bilgisi bekleniyor", "Warte auf das mitgeführte Inventar", "Esperando el inventario del personaje", "Aguardando o inventário do personagem"],
  chooseItem: ["Choose a carried item", "Çantadan bir eşya seç", "Mitgeführten Gegenstand auswählen", "Elige un objeto del inventario", "Escolha um item da bolsa"],
  emptyBag: ["Carried bag is empty", "Çanta boş", "Das mitgeführte Inventar ist leer", "La bolsa está vacía", "A bolsa está vazia"],
  eligibilityUnknown: ["Plus eligibility unavailable", "Artı basma uygunluğu bilinmiyor", "Eignung für Plus nicht verfügbar", "No se puede comprobar si admite mejoras", "Não foi possível verificar se aceita aprimoramento"],
  noEligibleGear: ["No eligible carried gear", "Çantada uygun ekipman yok", "Keine geeignete Ausrüstung im Inventar", "No hay equipo compatible en el inventario", "Não há equipamento compatível na bolsa"],
  showAll: ["Show every item", "Tüm eşyaları göster", "Alle Gegenstände anzeigen", "Mostrar todos los objetos", "Mostrar todos os itens"],
  itemIneligible: ["Plus is unavailable for this item in the current report.", "Mevcut rapora göre bu eşyaya artı basılamıyor.", "Laut aktuellem Bericht kann dieser Gegenstand nicht auf Plus gebracht werden.", "El informe actual no permite mejorar este objeto.", "O relatório atual não permite aprimorar este item."],
  plusSettings: ["Plus settings", "Artı basma ayarları", "Plus-Einstellungen", "Ajustes de mejora", "Configurações de aprimoramento"],
  stopAt: ["Stop at", "Durulacak artı seviyesi", "Anhalten bei", "Detener en", "Parar em"],
  successDelay: ["Success delay (ms)", "Başarı sonrası bekleme (ms)", "Wartezeit bei Erfolg (ms)", "Espera tras un éxito (ms)", "Espera após sucesso (ms)"],
  failureDelay: ["Failure delay (ms)", "Başarısızlık sonrası bekleme (ms)", "Wartezeit bei Fehlschlag (ms)", "Espera tras un fallo (ms)", "Espera após falha (ms)"],
  useFrom: ["Use from a plus level", "Kullanıma başlanacak artı seviyesi", "Ab Plus-Stufe verwenden", "Usar a partir de un nivel de mejora", "Usar a partir de um nível de aprimoramento"],
  thresholdInput: ["Use {material} from plus level", "{material} için başlangıç artı seviyesi", "{material} ab Plus-Stufe verwenden", "Usar {material} a partir del nivel", "Usar {material} a partir do nível"],
  attemptLimit: ["Attempt limit", "Deneme sınırı", "Versuchslimit", "Límite de intentos", "Limite de tentativas"],
  moveOnFailure: ["Move on after plus failure", "Artı basma başarısız olursa sıradakine geç", "Bei Plus-Fehlschlag zum nächsten Gegenstand wechseln", "Pasar al siguiente objeto si falla la mejora", "Passar para o próximo item se o aprimoramento falhar"],
  stopDestroyed: ["Stop if an item is destroyed", "Bir eşya yok olursa dur", "Anhalten, wenn ein Gegenstand zerstört wird", "Detener si se destruye un objeto", "Parar se um item for destruído"],
  addToQueue: ["Add to queue", "Kuyruğa ekle", "Zur Warteschlange hinzufügen", "Añadir a la cola", "Adicionar à fila"],
  reviewPlus: ["Review Plus job", "Artı basma görevini incele", "Plus-Auftrag prüfen", "Revisar la tarea de mejora", "Revisar o aprimoramento"],
  reviewPlusTarget: ["{item} in {slot} · {name} on {server}", "{server} sunucusundaki {name} · {slot}: {item}", "{item} in {slot} · {name} auf {server}", "{item} en {slot} · {name} en {server}", "{item} em {slot} · {name} em {server}"],
  reviewPlusOnlyQueues: ["This adds the job. Start runs the queue separately.", "Bu işlem görevi kuyruğa ekler. Kuyruğu çalıştırmak için ayrıca Başlat’ı seç.", "Damit fügst du den Auftrag hinzu. Die Warteschlange wird separat gestartet.", "Esto añade la tarea. La cola se inicia por separado.", "Isso adiciona a tarefa. A fila é iniciada separadamente."],
  reviewEnabled: ["Enabled", "Açık", "Aktiviert", "Activado", "Ativado"],
  reviewDisabled: ["Disabled", "Kapalı", "Deaktiviert", "Desactivado", "Desativado"],
  wholeNumber: ["Enter a whole number from {min} to {max}.", "{min} ile {max} arasında bir tam sayı gir.", "Gib eine ganze Zahl von {min} bis {max} ein.", "Introduce un número entero entre {min} y {max}.", "Insira um número inteiro entre {min} e {max}."],
  startWarning: ["Start {name}’s alchemy queue, including jobs added in phBot? This spends materials and can destroy gear.", "{name} karakterinin phBot’ta eklenen görevler dahil tüm simya kuyruğu başlatılsın mı? Bu işlem malzeme harcar ve eşyaları yok edebilir.", "Die Alchemiewarteschlange von {name} einschließlich der in phBot hinzugefügten Aufträge starten? Dabei werden Materialien verbraucht und Gegenstände können zerstört werden.", "¿Iniciar la cola de alquimia de {name}, incluidas las tareas añadidas en phBot? Esto consume materiales y puede destruir equipo.", "Iniciar a fila de alquimia de {name}, incluindo as tarefas adicionadas no phBot? Isso consome materiais e pode destruir equipamentos."],
  clearWarning: ["Clear every alchemy job for {name}, including jobs added in phBot?", "{name} karakterinin phBot’ta eklenenler dahil tüm simya görevleri silinsin mi?", "Alle Alchemieaufträge von {name} löschen, einschließlich der in phBot hinzugefügten Aufträge?", "¿Vaciar todas las tareas de alquimia de {name}, incluidas las añadidas en phBot?", "Limpar todas as tarefas de alquimia de {name}, incluindo as adicionadas no phBot?"],
  confirmStart: ["Confirm start", "Başlatmayı onayla", "Start bestätigen", "Confirmar inicio", "Confirmar início"],
  confirmClear: ["Confirm clear", "Temizlemeyi onayla", "Leeren bestätigen", "Confirmar vaciado", "Confirmar limpeza"],
  cancel: historyCopy.cancel,
  retry: ["Retry same request", "Aynı isteği yeniden gönder", "Dieselbe Anfrage wiederholen", "Reintentar la misma solicitud", "Tentar a mesma solicitação novamente"],
  summaryAndQueue: ["Alchemy summary and queue", "Simya özeti ve kuyruğu", "Alchemieübersicht und Warteschlange", "Resumen y cola de alquimia", "Resumo e fila de alquimia"],
  queue: ["Sroster queue", "Sroster kuyruğu", "Sroster-Warteschlange", "Cola de Sroster", "Fila do Sroster"],
  started: ["phBot accepted Start.", "phBot başlatma isteğini kabul etti.", "phBot hat den Start angenommen.", "phBot aceptó el inicio.", "O phBot aceitou o início."],
  queueUnavailable: ["Queue observations are unavailable.", "Kuyruk bilgisi alınamadı.", "Keine Beobachtungsdaten zur Warteschlange verfügbar.", "No hay datos observados de la cola.", "Os dados observados da fila estão indisponíveis."],
  emptyQueue: ["No jobs tracked from Sroster.", "Sroster üzerinden izlenen görev yok.", "Keine über Sroster erfassten Aufträge.", "Sroster no registra ninguna tarea.", "Nenhuma tarefa acompanhada pelo Sroster."],
  type: inventoryCopy.type,
  queueTarget: ["{item} · target {plus}", "{item} · hedef {plus}", "{item} · Ziel {plus}", "{item} · objetivo {plus}", "{item} · alvo {plus}"],
  changedQueueItem: ["{item} · item changed", "{item} · eşya değişti", "{item} · Gegenstand hat sich geändert", "{item} · el objeto cambió", "{item} · o item mudou"],
  attemptHistory: ["Attempt history", "Deneme geçmişi", "Verlauf der Versuche", "Historial de intentos", "Histórico de tentativas"],
  period: historyCopy.period,
  hours24: historyCopy.hours24,
  days7: historyCopy.days7,
  days30: historyCopy.days30,
  loadingAttempts: ["Loading alchemy attempts…", "Simya denemeleri yükleniyor…", "Alchemieversuche werden geladen…", "Cargando intentos de alquimia…", "Carregando tentativas de alquimia…"],
  noAttempts: ["No alchemy attempts reported in this period.", "Bu dönemde simya denemesi bildirilmedi.", "In diesem Zeitraum wurden keine Alchemieversuche gemeldet.", "No se registraron intentos de alquimia en este periodo.", "Nenhuma tentativa de alquimia foi registrada neste período."],
  when: historyCopy.when,
  material: ["Material", "Malzeme", "Material", "Material", "Material"],
  result: ["Result", "Sonuç", "Ergebnis", "Resultado", "Resultado"],
  succeeded: eventDetailCopy.succeeded,
  failed: eventDetailCopy.failed,
  olderAttempts: ["Older attempts", "Önceki denemeler", "Ältere Versuche", "Intentos anteriores", "Tentativas anteriores"],
  elixir: ["Elixir", "İksir", "Elixier", "Elixir", "Elixir"],
  magicStoneModel: ["Magic or bless stone · {model}", "Sihirli taş veya kutsama taşı · {model}", "Magie- oder Segensstein · {model}", "Piedra mágica o de bendición · {model}", "Pedra mágica ou de bênção · {model}"],
  attributeStoneModel: ["Attribute stone · {model}", "Nitelik taşı · {model}", "Attributstein · {model}", "Piedra de atributo · {model}", "Pedra de atributo · {model}"],
  last24: ["Last 24 hours", "Son 24 saat", "Letzte 24 Stunden", "Últimas 24 horas", "Últimas 24 horas"],
  loadingSummary: ["Loading alchemy summary…", "Simya özeti yükleniyor…", "Alchemieübersicht wird geladen…", "Cargando el resumen de alquimia…", "Carregando o resumo de alquimia…"],
  noElixirs: ["No elixir attempts reported.", "İksir denemesi bildirilmedi.", "Keine Elixierversuche gemeldet.", "No se registraron intentos con elixires.", "Nenhuma tentativa com elixir foi registrada."],
  elixirs: ["Elixirs", "İksirler", "Elixiere", "Elixires", "Elixires"],
  best: ["Best", "En iyi", "Bestwert", "Mejor", "Melhor"],
  now: ["Now", "Şu an", "Aktuell", "Actual", "Atual"],
  statusUnknown: ["Unknown status", "Durum bilinmiyor", "Unbekannter Status", "Estado desconocido", "Status desconhecido"],
  historyError: ["Could not load alchemy history.", "Simya geçmişi yüklenemedi.", "Der Alchemieverlauf konnte nicht geladen werden.", "No se pudo cargar el historial de alquimia.", "Não foi possível carregar o histórico de alquimia."],
  summaryError: ["Could not load the alchemy summary.", "Simya özeti yüklenemedi.", "Die Alchemieübersicht konnte nicht geladen werden.", "No se pudo cargar el resumen de alquimia.", "Não foi possível carregar o resumo de alquimia."],
  receiptError: ["Could not load the alchemy command status.", "Simya komutunun durumu yüklenemedi.", "Der Status des Alchemiebefehls konnte nicht geladen werden.", "No se pudo cargar el estado del comando de alquimia.", "Não foi possível carregar o status do comando de alquimia."],
  submitError: ["Could not send the alchemy command.", "Simya komutu gönderilemedi.", "Der Alchemiebefehl konnte nicht gesendet werden.", "No se pudo enviar el comando de alquimia.", "Não foi possível enviar o comando de alquimia."],
  staleCommand: ["The item, queue, or character state changed. Review the latest report before sending another command.", "Eşya, kuyruk veya karakterin durumu değişti. Yeni bir komut göndermeden önce son raporu incele.", "Der Gegenstand, die Warteschlange oder der Charakterstatus hat sich geändert. Prüfe den neuesten Bericht vor einem weiteren Befehl.", "El objeto, la cola o el estado del personaje cambió. Revisa el último informe antes de enviar otro comando.", "O item, a fila ou o estado do personagem mudou. Confira o relatório mais recente antes de enviar outro comando."],
  invalidCommand: ["The alchemy command parameters are invalid.", "Simya komutunun parametreleri geçersiz.", "Die Parameter des Alchemiebefehls sind ungültig.", "Los parámetros del comando de alquimia no son válidos.", "Os parâmetros do comando de alquimia são inválidos."],
  appearanceError: ["Could not load or save the inventory display preference.", "Envanter görünümü tercihi yüklenemedi veya kaydedilemedi.", "Die Einstellung zur Inventaranzeige konnte nicht geladen oder gespeichert werden.", "No se pudo cargar o guardar la preferencia de visualización del inventario.", "Não foi possível carregar ou salvar a preferência de exibição do inventário."],
} satisfies Record<string, Translation>;

export function alchemyGrade(plus: number | null, locale: Locale) {
  return plus == null ? "—" : `+${plus.toLocaleString(locale)}`;
}

export function alchemyGearName(name: string | null, model: number | null | undefined, locale: Locale) {
  const text = copyFor(alchemyCopy, locale);
  if (model == null) return name ?? text("unknownItem");
  const modelLabel = text("modelNumber", { number: String(model) });
  return name ? `${name} · ${modelLabel}` : modelLabel;
}

export function alchemyMaterial(attempt: HistoryEvent["alchemy_attempt"], locale: Locale) {
  if (!attempt) return "—";
  const text = copyFor(alchemyCopy, locale);
  const stone = attempt.stone;
  if (!stone) return text("elixir");
  return stone.name ?? text(stone.kind === "magic" ? "magicStoneModel" : "attributeStoneModel", {
    model: text("modelNumber", { number: String(stone.model) }),
  });
}

export function alchemyCommandResult(action: AlchemyAction, status: string, locale: Locale) {
  const label = copyFor(commandActionCopy, locale)(action);
  const state = Object.hasOwn(commandStatusCopy, status)
    ? copyFor(commandStatusCopy, locale)(status as keyof typeof commandStatusCopy)
    : copyFor(alchemyCopy, locale)("statusUnknown");
  return `${label} · ${state}`;
}
