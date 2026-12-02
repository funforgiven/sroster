import { historyCopy } from "./history-copy.ts";
import { inventoryCopy } from "./inventory-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";
import { notesCopy } from "./notes-copy.ts";
import { shellCopy } from "./shell-copy.ts";

export const itemPictureCopy = {
  title: inventoryCopy.itemPicture,
  dark: shellCopy.dark,
  light: shellCopy.light,
  pictureTheme: ["Picture theme", "Görsel teması", "Bilddesign", "Tema de la imagen", "Tema da imagem"],
  includeName: ["Include character name", "Karakter adını ekle", "Charakternamen einfügen", "Incluir nombre del personaje", "Incluir nome do personagem"],
  changed: ["The item changed. Waiting for its current details.", "Eşya değişti. Güncel bilgiler bekleniyor.", "Der Gegenstand hat sich geändert. Die aktuellen Details werden abgerufen.", "El objeto cambió. Esperando sus datos actuales.", "O item mudou. Aguardando os dados atuais."],
  unavailable: ["Picture unavailable.", "Görsel kullanılamıyor.", "Bild nicht verfügbar.", "Imagen no disponible.", "Imagem indisponível."],
  preparing: ["Preparing picture…", "Görsel hazırlanıyor…", "Bild wird vorbereitet…", "Preparando imagen…", "Preparando imagem…"],
  previewAlt: ["Item picture of {item}", "{item} eşyasının görseli", "Gegenstandsbild von {item}", "Imagen del objeto {item}", "Imagem do item {item}"],
  namedPreviewAlt: ["Item picture of {item} for {character}", "{character} karakterinin {item} eşyasının görseli", "Gegenstandsbild von {item} für {character}", "Imagen del objeto {item} de {character}", "Imagem do item {item} de {character}"],
  download: ["Download PNG", "PNG indir", "PNG herunterladen", "Descargar PNG", "Baixar PNG"],
  copyPicture: ["Copy picture", "Görseli kopyala", "Bild kopieren", "Copiar imagen", "Copiar imagem"],
  pictureCopied: ["Picture copied.", "Görsel kopyalandı.", "Bild kopiert.", "Imagen copiada.", "Imagem copiada."],
  copyPictureUnavailable: ["Clipboard unavailable. Use Download PNG to save the picture.", "Pano kullanılamıyor. Görseli kaydetmek için PNG indir seçeneğini kullan.", "Die Zwischenablage ist nicht verfügbar. Speichere das Bild über PNG herunterladen.", "El portapapeles no está disponible. Usa Descargar PNG para guardar la imagen.", "A área de transferência está indisponível. Use Baixar PNG para salvar a imagem."],
  share: ["Create seven-day picture link", "Yedi günlük görsel bağlantısı oluştur", "Bildlink für sieben Tage erstellen", "Crear enlace de imagen por siete días", "Criar link da imagem por sete dias"],
  updateShared: ["Update shared picture", "Paylaşılan görseli güncelle", "Geteiltes Bild aktualisieren", "Actualizar imagen compartida", "Atualizar imagem compartilhada"],
  sharedUpdated: ["Shared picture updated.", "Paylaşılan görsel güncellendi.", "Geteiltes Bild aktualisiert.", "Imagen compartida actualizada.", "Imagem compartilhada atualizada."],
  openShared: ["Open shared PNG", "Paylaşılan PNG’yi aç", "Geteiltes PNG öffnen", "Abrir PNG compartido", "Abrir PNG compartilhado"],
  copyLink: ["Copy link", "Bağlantıyı kopyala", "Link kopieren", "Copiar enlace", "Copiar link"],
  linkCopied: ["Link copied.", "Bağlantı kopyalandı.", "Link kopiert.", "Enlace copiado.", "Link copiado."],
  linkCopyUnavailable: ["Use Open shared PNG to copy the address.", "Adresi kopyalamak için paylaşılan PNG’yi aç.", "Öffne das geteilte PNG, um die Adresse zu kopieren.", "Abre el PNG compartido para copiar la dirección.", "Abra o PNG compartilhado para copiar o endereço."],
  expires: ["Expires {time}", "Geçerlilik sonu {time}", "Läuft ab am {time}", "Caduca el {time}", "Expira em {time}"],
  sharedTheme: ["Shared picture theme", "Paylaşılan görselin teması", "Design des geteilten Bildes", "Tema de la imagen compartida", "Tema da imagem compartilhada"],
  pictureLanguage: ["Shared picture language", "Paylaşılan görselin dili", "Sprache des geteilten Bildes", "Idioma de la imagen compartida", "Idioma da imagem compartilhada"],
  showName: ["Show character name", "Karakter adını göster", "Charakternamen anzeigen", "Mostrar nombre del personaje", "Mostrar nome do personagem"],
  update: ["Update picture", "Görseli güncelle", "Bild aktualisieren", "Actualizar imagen", "Atualizar imagem"],
  settingsChanged: [
    "The saved picture settings changed. Load the latest revision to continue.",
    "Kayıtlı görsel ayarları değişti. Devam etmek için son sürümü yükle.",
    "Die gespeicherten Bildeinstellungen wurden geändert. Lade die neueste Version, um fortzufahren.",
    "La configuración guardada de la imagen cambió. Carga la última versión para continuar.",
    "As configurações salvas da imagem mudaram. Carregue a versão mais recente para continuar.",
  ],
  discardAndLoad: notesCopy.discardAndLoad,
  revoke: ["Revoke picture link", "Görsel bağlantısını iptal et", "Bildlink widerrufen", "Revocar enlace de imagen", "Revogar link da imagem"],
  sharedPictures: ["Shared item pictures", "Paylaşılan eşya görselleri", "Geteilte Gegenstandsbilder", "Imágenes de objetos compartidas", "Imagens de itens compartilhadas"],
  empty: ["No active picture links.", "Etkin görsel bağlantısı yok.", "Keine aktiven Bildlinks.", "No hay enlaces de imagen activos.", "Nenhum link de imagem ativo."],
  loadingLinks: ["Loading picture links…", "Görsel bağlantıları yükleniyor…", "Bildlinks werden geladen…", "Cargando enlaces de imágenes…", "Carregando links de imagens…"],
} satisfies Record<string, Translation>;

export function pictureItemName(item: { name: string; name_known?: boolean | null }, locale: Locale) {
  return item.name_known === false ? copyFor(historyCopy, locale)("unknownItem") : item.name;
}
