import type { Translation } from "./locale";
import { characterPanels } from "./character-panels.ts";
import { inventoryCopy } from "./inventory-copy.ts";
import { marketCopy } from "./market-copy.ts";
import { shellCopy } from "./shell-copy.ts";

export const itemSearchCopy = {
  intro: ["Find an item across every character’s bags, storage, or stall.", "Tüm karakterlerin çantalarında, depolarında ve tezgâhlarında eşya bul.", "Finde Gegenstände in den Taschen, Lagern und Verkaufsständen aller Charaktere.", "Busca un objeto en las bolsas, almacenes o puestos de todos los personajes.", "Encontre itens nas bolsas, armazéns ou barracas de todos os personagens."],
  itemName: ["Item name", "Eşya adı", "Gegenstandsname", "Nombre del objeto", "Nome do item"],
  placeholder: ["Search by item name…", "Eşya adına göre ara…", "Nach Gegenstandsname suchen…", "Buscar por nombre del objeto…", "Buscar pelo nome do item…"],
  quickScope: ["Quick container scope", "Hızlı envanter filtresi", "Schnellauswahl für Behälter", "Filtro rápido de contenedores", "Filtro rápido de recipientes"],
  container: ["Container", "Envanter bölümü", "Behälter", "Contenedor", "Recipiente"],
  all: ["Everywhere", "Her yerde", "Überall", "En todas partes", "Em todos os lugares"],
  on_character: ["Carried", "Taşınan", "Mitgeführt", "En posesión", "Carregados"],
  onCharacterDetail: ["Carried by character", "Karakterin taşıdığı", "Vom Charakter mitgeführt", "En posesión del personaje", "Carregados pelo personagem"],
  instructions: ["Enter at least two characters. Search words can appear in any order.", "En az iki karakter gir. Arama sözcüklerinin sırası önemli değil.", "Gib mindestens zwei Zeichen ein. Die Reihenfolge der Suchwörter ist beliebig.", "Escribe al menos dos caracteres. Las palabras pueden aparecer en cualquier orden.", "Digite pelo menos dois caracteres. Os termos podem aparecer em qualquer ordem."],
  searching: ["Searching inventory…", "Envanter aranıyor…", "Inventar wird durchsucht…", "Buscando en el inventario…", "Buscando no inventário…"],
  totals: ["{items} in {places}", "{places} içinde {items}", "{items} an {places}", "{items} en {places}", "{items} em {places}"],
  singleItem: ["{count} item", "{count} eşya", "{count} Gegenstand", "{count} objeto", "{count} item"],
  manyItems: ["{count} items", "{count} eşya", "{count} Gegenstände", "{count} objetos", "{count} itens"],
  singlePlace: ["{count} place", "{count} konum", "{count} Fundstelle", "{count} lugar", "{count} local"],
  manyPlaces: ["{count} places", "{count} konum", "{count} Fundstellen", "{count} lugares", "{count} locais"],
  missingQuantityOne: ["Quantity unavailable in {count} place", "{count} konumda miktar bilinmiyor", "Menge an {count} Fundstelle unbekannt", "Cantidad no disponible en {count} lugar", "Quantidade indisponível em {count} local"],
  missingQuantityMany: ["Quantity unavailable in {count} places", "{count} konumda miktar bilinmiyor", "Menge an {count} Fundstellen unbekannt", "Cantidad no disponible en {count} lugares", "Quantidade indisponível em {count} locais"],
  reported: ["Last reported", "Son rapor", "Letzte Meldung", "Último informe", "Último relatório"],
  noMatches: ["No matching items.", "Eşleşen eşya yok.", "Keine passenden Gegenstände.", "No hay objetos que coincidan.", "Nenhum item correspondente."],
  results: ["Item search results", "Eşya arama sonuçları", "Suchergebnisse für Gegenstände", "Resultados de búsqueda de objetos", "Resultados da busca de itens"],
  pages: ["Result pages", "Sonuç sayfaları", "Ergebnisseiten", "Páginas de resultados", "Páginas de resultados"],
  title: shellCopy.items,
  character: shellCopy.character,
  search: marketCopy.search,
  previous: marketCopy.previous,
  next: marketCopy.next,
  item: inventoryCopy.item,
  quantity: inventoryCopy.quantity,
  slot: inventoryCopy.slot,
  storage: inventoryCopy.storageTab,
  guild: characterPanels.guild,
  stall: characterPanels.stall,
} satisfies Record<string, Translation>;
