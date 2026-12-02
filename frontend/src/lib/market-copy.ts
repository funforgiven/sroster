import { historyCopy } from "./history-copy.ts";
import type { Translation } from "./locale";
import { shellCopy } from "./shell-copy.ts";

export const marketCopy = {
  title: shellCopy.market,
  help: ["Items for sale in open stalls their owners have shared.", "Sahiplerinin paylaştığı açık tezgâhlardaki satılık eşyalar.", "Angebote aus offenen Ständen, deren Besitzer sie veröffentlicht haben.", "Objetos a la venta en puestos abiertos compartidos por sus dueños.", "Itens à venda em bancas abertas que os donos compartilharam."],
  server: ["Server", "Sunucu", "Server", "Servidor", "Servidor"],
  chooseServer: ["Choose a server", "Sunucu seç", "Server auswählen", "Elige un servidor", "Escolha um servidor"],
  item: historyCopy.item,
  search: historyCopy.search,
  sort: ["Sort", "Sırala", "Sortieren", "Ordenar", "Ordenar"],
  cheapest: ["Cheapest", "En ucuz", "Günstigste zuerst", "Más barato primero", "Mais barato primeiro"],
  dearest: ["Dearest", "En pahalı", "Teuerste zuerst", "Más caro primero", "Mais caro primeiro"],
  name: ["By name", "Ada göre", "Nach Name", "Por nombre", "Por nome"],
  category: ["Item category", "Eşya kategorisi", "Gegenstandskategorie", "Categoría del objeto", "Categoria do item"],
  seller: ["Seller", "Satıcı", "Verkäufer", "Vendedor", "Vendedor"],
  quantity: ["Quantity", "Miktar", "Menge", "Cantidad", "Quantidade"],
  price: ["Gold per item", "Eşya başına altın", "Gold pro Gegenstand", "Oro por objeto", "Ouro por item"],
  listings: ["Market listings", "Pazar ilanları", "Marktangebote", "Ofertas del mercado", "Anúncios do mercado"],
  serverListings: ["Market listings on {server}", "{server} sunucusundaki pazar ilanları", "Marktangebote auf {server}", "Ofertas del mercado en {server}", "Anúncios do mercado em {server}"],
  loading: ["Loading market…", "Pazar yükleniyor…", "Markt wird geladen…", "Cargando el mercado…", "Carregando o mercado…"],
  noMatches: ["No items match these filters.", "Bu filtrelere uyan eşya yok.", "Keine Gegenstände entsprechen diesen Filtern.", "Ningún objeto coincide con estos filtros.", "Nenhum item corresponde aos filtros."],
  noListings: ["No open stall listings.", "Açık tezgâh ilanı yok.", "Keine Angebote aus offenen Ständen.", "No hay ofertas de puestos abiertos.", "Não há anúncios de bancas abertas."],
  noServerListings: ["No open stall listings on {server}.", "{server} sunucusunda açık tezgâh ilanı yok.", "Keine Angebote aus offenen Ständen auf {server}.", "No hay ofertas de puestos abiertos en {server}.", "Não há anúncios de bancas abertas em {server}."],
  pageChanged: ["Listings changed. Go back to see the remaining items.", "İlanlar değişti. Kalan eşyaları görmek için önceki sayfaya dön.", "Die Angebote haben sich geändert. Gehe zurück, um die übrigen Gegenstände zu sehen.", "Las ofertas cambiaron. Vuelve atrás para ver los objetos restantes.", "Os anúncios mudaram. Volte para ver os itens restantes."],
  pages: ["Market pages", "Pazar sayfaları", "Marktseiten", "Páginas del mercado", "Páginas do mercado"],
  previous: ["Previous", "Önceki", "Zurück", "Anterior", "Anterior"],
  next: ["Next", "Sonraki", "Weiter", "Siguiente", "Próxima"],
} satisfies Record<string, Translation>;

export function marketEmptyState(listed: number | undefined, matches: number | undefined, offset: number, filtered: boolean) {
  if (listed === 0) return "server";
  if (offset > 0 && matches !== undefined && matches > 0) return "page";
  return filtered || listed !== undefined ? "filter" : "server";
}
