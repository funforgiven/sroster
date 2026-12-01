import type { Translation } from "../lib/locale";

export const assetCopy = {
  loading: ["Loading 3D region assets…", "3B bölge dosyaları yükleniyor…", "3D-Gebietsdaten werden geladen…", "Cargando recursos 3D de la región…", "Carregando recursos 3D da região…"],
  stalled: ["Waiting for the asset publisher…", "Dosya yayıncısı bekleniyor…", "Warte auf den Asset-Publisher…", "Esperando al publicador de recursos…", "Aguardando o publicador de recursos…"],
  missing: ["The publisher could not find this region’s 3D files.", "Yayıncı bu bölgenin 3B dosyalarını bulamadı.", "Der Publisher hat keine 3D-Dateien für dieses Gebiet gefunden.", "El publicador no encontró los archivos 3D de esta región.", "O publicador não encontrou os arquivos 3D desta região."],
  error: ["Could not load the region’s 3D assets.", "Bölgenin 3B dosyaları yüklenemedi.", "Die 3D-Daten des Gebiets konnten nicht geladen werden.", "No se pudieron cargar los recursos 3D de la región.", "Não foi possível carregar os recursos 3D da região."],
  busy: ["The asset queue is full. Try again shortly.", "Dosya kuyruğu dolu. Biraz sonra tekrar dene.", "Die Warteschlange für Assets ist voll. Versuche es gleich noch einmal.", "La cola de recursos está llena. Inténtalo de nuevo en breve.", "A fila de recursos está cheia. Tente novamente em instantes."],
  retry: ["Retry asset load", "Dosyaları yeniden yükle", "Assets erneut laden", "Volver a cargar los recursos", "Recarregar recursos"],
  progress: ["{ready} / {total} ({percent})", "{ready} / {total} ({percent})", "{ready} / {total} ({percent})", "{ready} / {total} ({percent})", "{ready} / {total} ({percent})"],
  terrain: ["Terrain", "Arazi", "Gelände", "Terreno", "Terreno"],
  meshes: ["Meshes", "Modeller", "3D-Modelle", "Modelos", "Modelos"],
  textures: ["Textures", "Dokular", "Texturen", "Texturas", "Texturas"],
  animations: ["Animations", "Animasyonlar", "Animationen", "Animaciones", "Animações"],
  effects: ["Effects", "Efektler", "Effekte", "Efectos", "Efeitos"],
  resources: ["Resources", "Dosyalar", "Ressourcen", "Recursos", "Recursos"],
} satisfies Record<string, Translation>;

export function assetCategory(name: string) {
  switch (name) {
    case "terrain": case "meshes": case "textures": case "animations": case "effects": return name;
    default: return "resources";
  }
}
