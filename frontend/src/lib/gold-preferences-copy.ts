import type { GoldComponent } from "./gold";
import { historyCopy } from "./history-copy.ts";
import { dailyCopy } from "./history-measurement-copy.ts";
import type { Translation } from "./locale";
import { notesCopy } from "./notes-copy.ts";

export const goldPreferencesCopy = {
  title: historyCopy.gold,
  help: ["Choose which sources count toward Gold today and Gold history.", "Bugünkü altın ve Altın geçmişi hesaplarına katılacak kaynakları seç.", "Wähle die Quellen für Gold heute und den Goldverlauf.", "Elige las fuentes que se incluyen en Oro de hoy y en el historial de oro.", "Escolha as fontes incluídas em Ouro hoje e no histórico de ouro."],
  count: ["Count in gold totals", "Altın toplamına kat", "In Goldsummen einbeziehen", "Incluir en el total de oro", "Incluir no total de ouro"],
  today: dailyCopy.today,
  savedTotal: ["Saved gold total today", "Bugünün kayıtlı altın toplamı", "Heutige Goldsumme nach gespeicherter Auswahl", "Total de oro de hoy según la selección guardada", "Total de ouro de hoje com a seleção salva"],
  roster: ["On the roster", "Karakter listesinde", "In der Charakterliste", "En la lista de personajes", "Na lista de personagens"],
  summed: ["All summed", "Tümü tek toplam", "Alles zusammen", "Todo sumado", "Tudo somado"],
  by_group: ["By group", "Gruba göre", "Nach Gruppe", "Por grupo", "Por grupo"],
  exclude: ["Leave out of roster and history gold", "Liste ve geçmiş altın toplamlarından çıkar", "Aus Goldsummen in Liste und Verlauf ausschließen", "Excluir del oro de la lista y del historial", "Excluir do ouro da lista e do histórico"],
  exclusionHelp: ["Excluded characters keep their individual gold history and other progress totals.", "Hariç tutulan karakterlerin kendi altın geçmişi ve diğer ilerleme toplamları korunur.", "Ausgeschlossene Charaktere behalten ihren eigenen Goldverlauf und ihre übrigen Fortschrittswerte.", "Los personajes excluidos conservan su historial de oro individual y los demás totales de progreso.", "Os personagens excluídos mantêm seu histórico individual de ouro e os outros totais de progresso."],
  none: ["No character", "Karakter yok", "Kein Charakter", "Ningún personaje", "Nenhum personagem"],
  selected: ["{count} characters", "{count} karakter", "{count} Charaktere", "{count} personajes", "{count} personagens"],
  chooseExclusions: ["Choose which characters to exclude. Current selection is {selection}.", "Hariç tutulacak karakterleri seç. Şu anki seçim {selection}.", "Wähle auszuschließende Charaktere. Aktuelle Auswahl ist {selection}.", "Elige qué personajes excluir. La selección actual es {selection}.", "Escolha quais personagens excluir. A seleção atual é {selection}."],
  empty: ["No accessible characters yet.", "Henüz erişilebilir karakter yok.", "Noch keine zugänglichen Charaktere.", "Aún no hay personajes accesibles.", "Ainda não há personagens acessíveis."],
  loading: ["Loading gold preferences…", "Altın tercihleri yükleniyor…", "Goldeinstellungen werden geladen…", "Cargando las preferencias de oro…", "Carregando as preferências de ouro…"],
  save: ["Save gold preferences", "Altın tercihlerini kaydet", "Goldeinstellungen speichern", "Guardar preferencias de oro", "Salvar preferências de ouro"],
  discard: ["Discard and reload", "Değişiklikleri at ve yeniden yükle", "Verwerfen und neu laden", "Descartar y volver a cargar", "Descartar e recarregar"],
  staleDraft: ["Gold preferences changed in another session. Discard this draft to edit the current preferences.", "Altın tercihleri başka bir oturumda değişti. Güncel tercihleri düzenlemek için bu taslağı at.", "Die Goldeinstellungen wurden in einer anderen Sitzung geändert. Verwirf diesen Entwurf, um die aktuellen Einstellungen zu bearbeiten.", "Las preferencias de oro cambiaron en otra sesión. Descarta este borrador para editar las preferencias actuales.", "As preferências de ouro mudaram em outra sessão. Descarte este rascunho para editar as preferências atuais."],
  saved: ["Gold preferences saved.", "Altın tercihleri kaydedildi.", "Goldeinstellungen gespeichert.", "Preferencias de oro guardadas.", "Preferências de ouro salvas."],
  close: notesCopy.close,
} satisfies Record<string, Translation>;

export const goldComponentHelp = {
  picked_up: ["Amounts from phBot’s pickup log.", "phBot toplama günlüğünde kaydedilen tutarlar.", "Beträge aus dem phBot-Aufhebeprotokoll.", "Importes del registro de recogida de phBot.", "Valores do registro de coleta do phBot."],
  stall_sales: ["Exact totals from confirmed stall sales.", "Doğrulanmış tezgâh satışlarının kesin tutarları.", "Exakte Beträge aus bestätigten Standverkäufen.", "Importes exactos de ventas confirmadas del puesto.", "Valores exatos de vendas confirmadas da banca."],
  exchange: ["Gold received minus gold sent in recorded player exchanges.", "Kaydedilen oyuncu takaslarında alınan altından gönderilen altın çıkarılır.", "Erhaltenes abzüglich abgegebenes Gold aus erfassten Tauschgeschäften mit anderen Spielern.", "Oro recibido menos oro enviado en intercambios con jugadores registrados por Sroster.", "Ouro recebido menos ouro enviado nas trocas entre jogadores registradas pelo Sroster."],
  town_sales: ["Net gains between reports near the same merchant.", "Aynı satıcının yakınındaki bildirimler arasındaki net kazanç.", "Nettogewinne zwischen Meldungen in der Nähe desselben Händlers.", "Ganancia neta entre informes cerca del mismo comerciante.", "Ganhos líquidos entre relatórios perto do mesmo mercador."],
  town_spend: ["Net losses between reports near the same merchant. Simultaneous sales and purchases contribute only their difference.", "Aynı satıcının yakınındaki bildirimler arasındaki net harcama. Aynı aralıktaki alış ve satışların farkı hesaba katılır.", "Nettoverluste zwischen Meldungen in der Nähe desselben Händlers. Bei gleichzeitigen Käufen und Verkäufen zählt die Differenz.", "Pérdidas netas entre informes cerca del mismo comerciante. De ventas y compras simultáneas cuenta solo la diferencia.", "Perdas líquidas entre relatórios perto do mesmo mercador. Compras e vendas simultâneas contribuem apenas com a diferença."],
  other: ["Remaining balance change, including older and unattributed amounts.", "Eski ve kaynağı belirlenemeyen tutarlar dahil kalan bakiye değişimi.", "Übrige Saldoänderung einschließlich älterer und nicht zugeordneter Beträge.", "Variación restante del saldo, incluidos los importes antiguos o sin atribuir.", "Variação restante do saldo, incluindo valores antigos ou sem atribuição."],
} satisfies Record<GoldComponent, Translation>;
