import { characterCopy } from "./character-copy.ts";
import type { Locale, Translation } from "./locale";
import { notesCopy } from "./notes-copy.ts";
import { profileEditorCopy } from "./profile-editor-copy.ts";
import { routeCopy } from "./route-copy.ts";

const cancelReview: Translation = ["Cancel review", "İncelemeyi iptal et", "Prüfung abbrechen", "Cancelar revisión", "Cancelar revisão"];

export const trainingScriptCopy = {
  title: ["Training walk script", "Antrenman yürüyüş betiği", "Laufskript fürs Training", "Script de recorrido de entrenamiento", "Script de caminhada do treino"],
  changeNamed: ["Change walk script for {area}", "{area} için yürüyüş betiğini değiştir", "Laufskript für {area} ändern", "Cambiar el script de recorrido de {area}", "Alterar script de caminhada de {area}"],
  localHelp: ["PC-local scripts stay on the phBot computer. Choose No script to clear an assignment.", "Yerel betikler phBot bilgisayarında kalır. Atamayı kaldırmak için Betik yok seçeneğini kullan.", "Lokale Skripte bleiben auf dem phBot-Rechner. Wähle Kein Skript, um eine Zuweisung zu entfernen.", "Los scripts locales se quedan en el equipo de phBot. Elige Sin script para quitar una asignación.", "Os scripts locais ficam no computador do phBot. Escolha Sem script para remover uma atribuição."],
  target: ["{server} · {profile} · {area}", "{server} · {profile} · {area}", "{server} · {profile} · {area}", "{server} · {profile} · {area}", "{server} · {profile} · {area}"],
  loadingAreas: ["Loading saved areas…", "Kayıtlı alanlar yükleniyor…", "Gespeicherte Gebiete werden geladen…", "Cargando zonas guardadas…", "Carregando áreas salvas…"],
  unavailable: ["Script changes are unavailable for this area.", "Bu alanda betik değiştirilemiyor.", "Das Skript dieses Gebiets kann derzeit nicht geändert werden.", "No se puede cambiar el script de esta zona.", "Não é possível alterar o script desta área."],
  area: ["Saved area", "Kayıtlı alan", "Gespeichertes Gebiet", "Zona guardada", "Área salva"],
  chooseArea: ["Choose an area", "Alan seç", "Gebiet auswählen", "Elige una zona", "Escolha uma área"],
  assigned: ["A script is assigned.", "Bir betik atanmış.", "Ein Skript ist zugewiesen.", "Hay un script asignado.", "Há um script atribuído."],
  currentScript: ["Current: {script}", "Geçerli: {script}", "Aktuell: {script}", "Actual: {script}", "Atual: {script}"],
  inlineScript: ["Script saved in this area", "Bu alanda kayıtlı betik", "In diesem Gebiet gespeichertes Skript", "Script guardado en esta zona", "Script salvo nesta área"],
  unassigned: ["No script is assigned.", "Atanmış betik yok.", "Kein Skript ist zugewiesen.", "No hay ningún script asignado.", "Nenhum script está atribuído."],
  walkScript: ["Walk script", "Yürüyüş betiği", "Laufskript", "Script de recorrido", "Script de caminhada"],
  chooseScript: ["Choose a script", "Betik seç", "Skript auswählen", "Elige un script", "Escolha um script"],
  noScript: ["No script", "Betik yok", "Kein Skript", "Sin script", "Sem script"],
  localGroup: ["On the phBot PC", "phBot bilgisayarında", "Auf dem phBot-PC", "En el equipo de phBot", "No computador com phBot"],
  areaGroup: ["From other saved areas", "Diğer kayıtlı alanlardan", "Aus anderen gespeicherten Gebieten", "De otras zonas guardadas", "De outras áreas salvas"],
  libraryGroup: ["From your library", "Kitaplığından", "Aus deiner Bibliothek", "De tu biblioteca", "Da sua biblioteca"],
  loadingScripts: ["Loading saved scripts…", "Kayıtlı betikler yükleniyor…", "Gespeicherte Skripte werden geladen…", "Cargando scripts guardados…", "Carregando scripts salvos…"],
  noScripts: ["Save a walk script from the {map}.", "{map} üzerinden bir yürüyüş betiği kaydet.", "Speichere ein Laufskript über die {map}.", "Guarda un script de recorrido desde el {map}.", "Salve um script de caminhada pelo {map}."],
  characterMap: ["character map", "karakter haritası", "Charakterkarte", "mapa del personaje", "mapa do personagem"],
  incompatible: ["This script contains commands outside the supported walk, wait and teleport format.", "Bu betik desteklenen walk, wait ve teleport biçiminin dışında komutlar içeriyor.", "Dieses Skript enthält Befehle außerhalb des unterstützten Formats mit walk, wait und teleport.", "Este script contiene comandos distintos de los admitidos: walk, wait y teleport.", "Este script contém comandos além dos aceitos: walk, wait e teleport."],
  removePrompt: ["Clear the walk script for {area} on {character} in {profile}?", "{character} için {profile} profilindeki {area} alanının yürüyüş betiği kaldırılsın mı?", "Laufskript für {area} bei {character} im Profil {profile} entfernen?", "¿Quitar el script de recorrido de {area} para {character} en el perfil {profile}?", "Remover o script de caminhada de {area} para {character} no perfil {profile}?"],
  copyPrompt: ["Copy the walk script from {script} to {area} on {character} in {profile}?", "{script} alanının yürüyüş betiği {character} için {profile} profilindeki {area} alanına kopyalansın mı?", "Laufskript aus {script} nach {area} bei {character} im Profil {profile} kopieren?", "¿Copiar el script de recorrido de {script} a {area} para {character} en el perfil {profile}?", "Copiar o script de caminhada de {script} para {area} em {character}, no perfil {profile}?"],
  assignPrompt: ["Assign {script} to {area} on {character} in {profile}?", "{script} betiği {character} için {profile} profilindeki {area} alanına atansın mı?", "{script} dem Gebiet {area} bei {character} im Profil {profile} zuweisen?", "¿Asignar {script} a {area} para {character} en el perfil {profile}?", "Atribuir {script} a {area} em {character}, no perfil {profile}?"],
  changed: ["The target changed. Review the current area again.", "Hedef değişti. Güncel alanı tekrar incele.", "Das Ziel hat sich geändert. Prüfe das aktuelle Gebiet erneut.", "El destino cambió. Vuelve a revisar la zona actual.", "O destino mudou. Revise a área atual novamente."],
  confirmRemoval: ["Confirm removal", "Kaldırmayı onayla", "Entfernen bestätigen", "Confirmar eliminación", "Confirmar remoção"],
  confirmAssignment: ["Confirm assignment", "Atamayı onayla", "Zuweisung bestätigen", "Confirmar asignación", "Confirmar atribuição"],
  cancelReview,
  reviewRemoval: ["Review removal", "Kaldırmayı incele", "Entfernen prüfen", "Revisar eliminación", "Revisar remoção"],
  reviewAssignment: ["Review assignment", "Atamayı incele", "Zuweisung prüfen", "Revisar asignación", "Revisar atribuição"],
  close: ["Close script editor", "Betik düzenleyicisini kapat", "Skripteditor schließen", "Cerrar editor de scripts", "Fechar editor de scripts"],
  feedback: ["Walk script change", "Yürüyüş betiği değişikliği", "Laufskriptänderung", "Cambio de script de recorrido", "Alteração do script de caminhada"],
} satisfies Record<string, Translation>;

export const trainingConditionCopy = {
  title: ["Training conditions", "Antrenman koşulları", "Trainingsbedingungen", "Condiciones de entrenamiento", "Condições de treino"],
  loading: ["Loading training conditions…", "Antrenman koşulları yükleniyor…", "Trainingsbedingungen werden geladen…", "Cargando condiciones de entrenamiento…", "Carregando condições de treino…"],
  unavailable: ["Saved training conditions are unavailable for this profile.", "Bu profilin kayıtlı antrenman koşulları kullanılamıyor.", "Für dieses Profil sind keine Daten zu gespeicherten Trainingsbedingungen verfügbar.", "Las condiciones de entrenamiento guardadas de este perfil no están disponibles.", "As condições de treino salvas deste perfil estão indisponíveis."],
  add: ["Add condition", "Koşul ekle", "Bedingung hinzufügen", "Añadir condición", "Adicionar condição"],
  behavior: ["phBot changes to the selected training area when the condition is met.", "Koşul sağlandığında phBot seçilen antrenman alanına geçer.", "phBot wechselt zum ausgewählten Trainingsgebiet, sobald die Bedingung erfüllt ist.", "phBot cambia a la zona de entrenamiento seleccionada cuando se cumple la condición.", "O phBot muda para a área de treino selecionada quando a condição é atendida."],
  clear: routeCopy.clear,
  saved: ["Saved training conditions", "Kayıtlı antrenman koşulları", "Gespeicherte Trainingsbedingungen", "Condiciones de entrenamiento guardadas", "Condições de treino salvas"],
  condition: ["Condition", "Koşul", "Bedingung", "Condición", "Condição"],
  changeTo: ["Change to", "Geçilecek alan", "Wechseln zu", "Cambiar a", "Mudar para"],
  actions: ["Actions", "İşlemler", "Aktionen", "Acciones", "Ações"],
  levelSummary: ["Level {level}", "Seviye {level}", "Stufe {level}", "Nivel {level}", "Nível {level}"],
  unsupported: ["Unsupported condition", "Desteklenmeyen koşul", "Nicht unterstützte Bedingung", "Condición no compatible", "Condição sem suporte"],
  edit: notesCopy.edit,
  remove: notesCopy.remove,
  editRow: ["Edit condition {index}", "{index}. koşulu düzenle", "Bedingung {index} bearbeiten", "Editar condición {index}", "Editar condição {index}"],
  removeRow: ["Remove condition {index}", "{index}. koşulu kaldır", "Bedingung {index} entfernen", "Quitar condición {index}", "Remover condição {index}"],
  empty: ["No training conditions saved.", "Kayıtlı antrenman koşulu yok.", "Keine Trainingsbedingungen gespeichert.", "No hay condiciones de entrenamiento guardadas.", "Nenhuma condição de treino salva."],
  editor: ["Training condition editor", "Antrenman koşulu düzenleyicisi", "Editor für Trainingsbedingungen", "Editor de condiciones de entrenamiento", "Editor de condições de treino"],
  changed: ["The saved conditions changed. Close this edit and reopen the current rule.", "Kayıtlı koşullar değişti. Bu düzenlemeyi kapatıp güncel kuralı yeniden aç.", "Die gespeicherten Bedingungen haben sich geändert. Schließe die Bearbeitung und öffne die aktuelle Regel erneut.", "Las condiciones guardadas cambiaron. Cierra esta edición y vuelve a abrir la regla actual.", "As condições salvas mudaram. Feche esta edição e reabra a regra atual."],
  level: characterCopy.level,
  review: ["Review change", "Değişikliği incele", "Änderung prüfen", "Revisar cambio", "Revisar alteração"],
  reviewTitle: ["Review training conditions", "Antrenman koşullarını incele", "Trainingsbedingungen prüfen", "Revisar condiciones de entrenamiento", "Revisar condições de treino"],
  clearPrompt: ["Remove all saved training conditions.", "Tüm kayıtlı antrenman koşullarını kaldır.", "Alle gespeicherten Trainingsbedingungen entfernen.", "Quitar todas las condiciones de entrenamiento guardadas.", "Remover todas as condições de treino salvas."],
  removePrompt: ["Remove level {level} → {area}.", "Seviye {level} → {area} koşulunu kaldır.", "Stufe {level} → {area} entfernen.", "Quitar nivel {level} → {area}.", "Remover nível {level} → {area}."],
  replacePrompt: ["Replace level {oldLevel} → {oldArea} with level {level} → {area}.", "Seviye {oldLevel} → {oldArea} koşulunu Seviye {level} → {area} ile değiştir.", "Stufe {oldLevel} → {oldArea} durch Stufe {level} → {area} ersetzen.", "Sustituir nivel {oldLevel} → {oldArea} por nivel {level} → {area}.", "Substituir nível {oldLevel} → {oldArea} por nível {level} → {area}."],
  addPrompt: ["Level {level} → {area}.", "Seviye {level} → {area}.", "Stufe {level} → {area}.", "Nivel {level} → {area}.", "Nível {level} → {area}."],
  confirm: profileEditorCopy.confirm,
  back: ["Back", "Geri", "Zurück", "Volver", "Voltar"],
  cancel: notesCopy.cancel,
  close: notesCopy.close,
  feedback: ["Training conditions save", "Antrenman koşullarını kaydetme", "Trainingsbedingungen speichern", "Guardado de condiciones de entrenamiento", "Gravação de condições de treino"],
} satisfies Record<string, Translation>;

export const profileBackupCopy = {
  title: ["Restore profile backup", "Profil yedeğini geri yükle", "Profilsicherung wiederherstellen", "Restaurar copia del perfil", "Restaurar backup do perfil"],
  unavailable: ["Profile backups are unavailable from this reporter.", "Bu yayıncının profil yedekleri kullanılamıyor.", "Von diesem Publisher sind keine Profilsicherungen verfügbar.", "Las copias de perfiles de este publicador no están disponibles.", "Os backups de perfil deste publicador estão indisponíveis."],
  empty: ["No dated backups are available for this character.", "Bu karakter için tarihli yedek yok.", "Für diesen Charakter gibt es keine datierten Sicherungen.", "No hay copias con fecha para este personaje.", "Não há backups com data para este personagem."],
  active: ["Active profile · {profile}", "Etkin profil · {profile}", "Aktives Profil · {profile}", "Perfil activo · {profile}", "Perfil ativo · {profile}"],
  backup: ["Backup", "Yedek", "Sicherung", "Copia", "Backup"],
  choose: ["Choose a backup", "Yedek seç", "Sicherung auswählen", "Elige una copia", "Escolha um backup"],
  choice: ["{date} · {profile}", "{date} · {profile}", "{date} · {profile}", "{date} · {profile}", "{date} · {profile}"],
  prompt: [
    "Replace the saved settings in {destination} for {character} on {server} with the {date} backup of {source}?",
    "{server} sunucusundaki {character} için {destination} profilinin kayıtlı ayarları {source} profilinin {date} tarihli yedeğiyle değiştirilsin mi?",
    "Gespeicherte Einstellungen in {destination} für {character} auf {server} durch die Sicherung von {source} vom {date} ersetzen?",
    "¿Sustituir los ajustes guardados de {destination} para {character} en {server} por la copia de {source} del {date}?",
    "Substituir as configurações salvas de {destination} para {character} em {server} pelo backup de {source} de {date}?",
  ],
  effect: ["phBot will reload the destination profile. Its current settings are saved locally before replacement.", "phBot hedef profili yeniden yükler. Mevcut ayarlar değiştirilmeden önce yerel olarak kaydedilir.", "phBot lädt das Zielprofil neu. Seine aktuellen Einstellungen werden vor dem Ersetzen lokal gespeichert.", "phBot volverá a cargar el perfil de destino. Sus ajustes actuales se guardan localmente antes de sustituirlos.", "O phBot recarregará o perfil de destino. As configurações atuais são salvas localmente antes da substituição."],
  confirm: ["Confirm restore", "Geri yüklemeyi onayla", "Wiederherstellung bestätigen", "Confirmar restauración", "Confirmar restauração"],
  cancelReview,
  review: ["Review restore", "Geri yüklemeyi incele", "Wiederherstellung prüfen", "Revisar restauración", "Revisar restauração"],
  feedback: ["Profile restore", "Profil geri yükleme", "Profilwiederherstellung", "Restauración de perfil", "Restauração de perfil"],
} satisfies Record<string, Translation>;

export const profileSwitchCopy = {
  profile: characterCopy.profile,
  current: ["{profile} (active)", "{profile} (etkin)", "{profile} (aktiv)", "{profile} (activo)", "{profile} (ativo)"],
  choicesUnavailable: [
    "Profile choices are unavailable from this reporter.", "Bu yayıncıdan profil seçenekleri alınamıyor.",
    "Von diesem Publisher sind keine Profiloptionen verfügbar.", "Las opciones de perfil no están disponibles desde este publicador.",
    "As opções de perfil deste publicador estão indisponíveis.",
  ],
  offline: [
    "Connect the character to change its profile.", "Profili değiştirmek için karakteri oyuna bağlayın.",
    "Verbinde den Charakter, um sein Profil zu wechseln.", "Conecta el personaje para cambiar su perfil.",
    "Conecte o personagem para alterar o perfil.",
  ],
  review: ["Review profile change", "Profil değişikliğini incele", "Profilwechsel prüfen", "Revisar cambio de perfil", "Revisar alteração de perfil"],
  prompt: [
    "Switch {name} on {server} from {from} to {to}?", "{server} sunucusundaki {name}, {from} profilinden {to} profiline geçirilsin mi?",
    "Das Profil von {name} auf {server} von {from} zu {to} wechseln?", "¿Cambiar el perfil de {name} en {server} de {from} a {to}?",
    "Mudar o perfil de {name} em {server} de {from} para {to}?",
  ],
  confirm: ["Confirm profile change", "Profil değişikliğini onayla", "Profilwechsel bestätigen", "Confirmar cambio de perfil", "Confirmar alteração de perfil"],
  cancelReview,
  feedback: ["Profile change", "Profil değişikliği", "Profilwechsel", "Cambio de perfil", "Alteração de perfil"],
} satisfies Record<string, Translation>;

export function formatProfileBackupDate(day: string, locale: Locale) {
  const date = new Date(`${day}T00:00:00Z`);
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day) || !Number.isFinite(date.getTime())
    || date.toISOString().slice(0, 10) !== day) return day;
  return date.toLocaleDateString(locale, { dateStyle: "medium", timeZone: "UTC" });
}
