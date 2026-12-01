import { inventoryCopy } from "./inventory-copy.ts";
import { mapCopy } from "./map-copy.ts";
import { profileEditorCopy } from "./profile-editor-copy.ts";
import { questCopy } from "./quest-copy.ts";
import { trainingAreaCopy } from "./training-area-copy.ts";
import type { Translation } from "./locale";

export const trainingFlowerCopy = {
  title: ["Training flowers", "Antrenman çiçekleri", "Trainingsblumen", "Flores de entrenamiento", "Flores de treino"],
  loading: ["Loading saved flower settings…", "Kayıtlı çiçek ayarları yükleniyor…", "Gespeicherte Blumeneinstellungen werden geladen…", "Cargando ajustes de flores guardados…", "Carregando configurações de flores salvas…"],
  noSettings: ["Saved flower settings are unavailable from this profile.", "Bu profilin kayıtlı çiçek ayarları kullanılamıyor.", "Für dieses Profil sind keine gespeicherten Blumeneinstellungen verfügbar.", "Los ajustes de flores guardados no están disponibles para este perfil.", "As configurações de flores salvas estão indisponíveis para este perfil."],
  noSlots: ["This profile has no readable flower slots.", "Bu profilde okunabilir çiçek yuvası yok.", "Dieses Profil enthält keine lesbaren Blumenplätze.", "Este perfil no tiene espacios de flores que se puedan leer.", "Este perfil não tem espaços de flores que possam ser lidos."],
  noSwitch: ["The summon switch is unavailable.", "Çağırma anahtarı kullanılamıyor.", "Der Schalter zum Beschwören ist nicht verfügbar.", "El interruptor de invocación no está disponible.", "O controle de invocação está indisponível."],
  summonTraining: ["Summon flowers in the training area", "Antrenman alanında çiçek çağır", "Blumen im Trainingsgebiet beschwören", "Invocar flores en la zona de entrenamiento", "Invocar flores na área de treino"],
  summonState: ["Summon flowers · {state}", "Çiçek çağırma · {state}", "Blumen beschwören · {state}", "Invocar flores · {state}", "Invocar flores · {state}"],
  slot: ["Flower {number}", "{number}. çiçek", "Blume {number}", "Flor {number}", "Flor {number}"],
  enabled: questCopy.enabled,
  item: inventoryCopy.item,
  unknownItem: ["Unrecognized flower", "Tanınmayan çiçek", "Unbekannte Blume", "Flor no reconocida", "Flor não reconhecida"],
  region: trainingAreaCopy.region,
  x: trainingAreaCopy.x,
  y: trainingAreaCopy.y,
  position: ["{region} · X {x} · Y {y}", "{region} · X {x} · Y {y}", "{region} · X {x} · Y {y}", "{region} · X {x} · Y {y}", "{region} · X {x} · Y {y}"],
  regionId: trainingAreaCopy.regionId,
  here: ["Here", "Burada", "Hier", "Aquí", "Aqui"],
  map: ["Map", "Harita", "Karte", "Mapa", "Mapa"],
  noSpot: ["No spot", "Konum yok", "Keine Position", "Sin ubicación", "Sem local"],
  noSlot: ["Saved slot unavailable.", "Kayıtlı yuva kullanılamıyor.", "Gespeicherter Platz nicht verfügbar.", "Espacio guardado no disponible.", "Espaço salvo indisponível."],
  selectSpot: ["Choose a spot for flower {number} in region {id}.", "{id} bölgesinde {number}. çiçek için konum seç.", "Wähle in Region {id} eine Position für Blume {number}.", "Elige una ubicación para la flor {number} en la región {id}.", "Escolha um local para a flor {number} na região {id}."],
  invalidSpot: ["Enter a region from 1 to {maxRegion} and both coordinates within ±{maxCoordinate}, or clear the spot.", "1 ile {maxRegion} arasında bir bölge ve ±{maxCoordinate} aralığında iki koordinat gir ya da konumu temizle.", "Gib eine Region zwischen 1 und {maxRegion} und beide Koordinaten innerhalb von ±{maxCoordinate} ein oder entferne die Position.", "Introduce una región entre 1 y {maxRegion} y ambas coordenadas dentro de ±{maxCoordinate}, o borra la ubicación.", "Informe uma região entre 1 e {maxRegion} e as duas coordenadas entre ±{maxCoordinate}, ou limpe o local."],
  reviewTitle: ["Review flower settings", "Çiçek ayarlarını incele", "Blumeneinstellungen prüfen", "Revisar ajustes de flores", "Revisar configurações de flores"],
  review: questCopy.reviewChanges,
  confirm: profileEditorCopy.confirm,
  cancelReview: profileEditorCopy.cancelReview,
  discard: profileEditorCopy.discard,
  on: profileEditorCopy.on,
  off: profileEditorCopy.off,
  unavailable: profileEditorCopy.unavailable,
  edit: ["Edit flowers", "Çiçekleri düzenle", "Blumen bearbeiten", "Editar flores", "Editar flores"],
  receipt: ["Flower settings save", "Çiçek ayarları kaydı", "Blumeneinstellungen speichern", "Guardado de ajustes de flores", "Gravação das configurações de flores"],
  mapControls: ["Flower map controls", "Çiçek haritası kontrolleri", "Steuerung der Blumenkarte", "Controles del mapa de flores", "Controles do mapa de flores"],
  mapRegion: ["Flower positions in region {id}", "{id} bölgesindeki çiçek konumları", "Blumenpositionen in Region {id}", "Posiciones de flores en la región {id}", "Posições das flores na região {id}"],
  zoomIn: mapCopy.zoomIn,
  zoomOut: mapCopy.zoomOut,
  center: mapCopy.recenter,
  livePosition: trainingAreaCopy.currentPosition,
} satisfies Record<string, Translation>;
