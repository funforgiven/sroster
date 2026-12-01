import { historyCopy } from "./history-copy.ts";
import type { Translation } from "./locale";

export const inventoryCopy = {
  item: historyCopy.item,
  model: historyCopy.model,
  drop: historyCopy.drop,
  rare: historyCopy.rare,
  standard: historyCopy.standard,
  type: ["Type", "Tür", "Art", "Tipo", "Tipo"],
  slot: ["Slot", "Yuva", "Platz", "Espacio", "Espaço"],
  quantity: ["Quantity", "Miktar", "Menge", "Cantidad", "Quantidade"],
  plus: ["Plus", "Artı", "Plus", "Mejora", "Melhoria"],
  durability: ["Durability", "Dayanıklılık", "Haltbarkeit", "Durabilidad", "Durabilidade"],
  enhancement: ["Enhancement", "Güçlendirme", "Verstärkung", "Mejora", "Melhoria"],
  itemLevel: ["Item level", "Eşya seviyesi", "Gegenstandsstufe", "Nivel del objeto", "Nível do item"],
  maxStack: ["Max stack", "Yığın sınırı", "Maximale Stapelgröße", "Tamaño máximo de la pila", "Pilha máxima"],
  cashItem: ["Cash item", "Mağaza eşyası", "Shopgegenstand", "Objeto de la tienda", "Item da loja"],
  rarity: ["Rarity", "Nadirlik", "Seltenheit", "Rareza", "Raridade"],
  goldPerItem: ["Gold per item", "Eşya başına altın", "Gold pro Gegenstand", "Oro por objeto", "Ouro por item"],
  totalGold: ["Total gold", "Toplam altın", "Gold gesamt", "Oro total", "Ouro total"],
  yes: ["Yes", "Evet", "Ja", "Sí", "Sim"],
  no: ["No", "Hayır", "Nein", "No", "Não"],
  itemPicture: ["Item picture", "Eşya görseli", "Gegenstandsbild", "Imagen del objeto", "Imagem do item"],
  openingPicture: ["Opening picture…", "Görsel açılıyor…", "Bild wird geöffnet…", "Abriendo imagen…", "Abrindo imagem…"],
  close: ["Close", "Kapat", "Schließen", "Cerrar", "Fechar"],
  loadingInventory: ["Loading inventory…", "Envanter yükleniyor…", "Inventar wird geladen…", "Cargando inventario…", "Carregando inventário…"],
} satisfies Record<string, Translation>;
