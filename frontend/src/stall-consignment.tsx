import { useQuery } from "@tanstack/react-query";
import { ItemCard, type CardItem } from "./item-card";
import { readableQueryData, api } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { stallCopy } from "./lib/stall-copy";
import { historyCopy } from "./lib/history-copy";
import { useCopy, useLocale, type Translation } from "./lib/locale";
import { RequestErrorText } from "./request-error-text";

type Listing = {
  id: number;
  model: number;
  name: string | null;
  quantity: number | null;
  price: string | null;
  state: "listed" | "sold" | "expired" | "removed" | "unknown";
  native_state: number;
  expires_at: number | null;
  details?: Omit<CardItem, "name" | "name_known" | "model" | "quantity" | "total_gold">;
};

type Consignment = {
  status: "ready" | "waiting" | "unavailable";
  observed_at: number | null;
  fresh: boolean;
  cards?: boolean;
  items: Listing[];
};

const copy = {
  title: stallCopy.consignment,
  item: historyCopy.item,
  price: ["Price", "Fiyat", "Preis", "Precio", "Preço"],
  state: ["State", "Durum", "Status", "Estado", "Estado"],
  listed: ["Listed", "Satışta", "Eingestellt", "En venta", "À venda"],
  sold: ["Sold", "Satıldı", "Verkauft", "Vendido", "Vendido"],
  expired: ["Expired", "Süresi doldu", "Abgelaufen", "Caducado", "Expirado"],
  removed: ["Removed", "Kaldırıldı", "Entfernt", "Retirado", "Removido"],
  unknownState: ["State {code}", "Durum {code}", "Status {code}", "Estado {code}", "Estado {code}"],
  unknownPrice: ["Unknown", "Bilinmiyor", "Unbekannt", "Desconocido", "Desconhecido"],
  model: ["Model {id}", "Model {id}", "Modell {id}", "Modelo {id}", "Modelo {id}"],
  loading: ["Loading consignment…", "Konsinye yükleniyor…", "Kommissionshandel wird geladen…", "Cargando consignación…", "Carregando consignação…"],
  unavailable: ["Consignment observations are unavailable.", "Konsinye verileri mevcut değil.", "Kommissionsdaten sind nicht verfügbar.", "No hay datos de consignación disponibles.", "Os dados de consignação estão indisponíveis."],
  waiting: ["Waiting for phBot to observe this character’s consignment list.", "phBot’un bu karakterin konsinye listesini okuması bekleniyor.", "Warten auf die Kommissionsliste dieses Charakters von phBot.", "Esperando a que phBot lea la lista de consignación de este personaje.", "Aguardando o phBot ler a lista de consignação deste personagem."],
  empty: ["No items on consignment.", "Konsinyede eşya yok.", "Keine Waren im Kommissionshandel.", "No hay artículos en consignación.", "Nenhum item em consignação."],
  lastSeen: ["Observed {time}", "{time} tarihinde gözlemlendi", "Beobachtet am {time}", "Observado el {time}", "Observado em {time}"],
  stale: ["Showing the last observed list.", "Son gözlemlenen liste gösteriliyor.", "Die letzte beobachtete Liste wird angezeigt.", "Se muestra la última lista observada.", "A última lista observada é exibida."],
  expires: ["Expires {time}", "Bitiş {time}", "Läuft ab am {time}", "Caduca el {time}", "Expira em {time}"],
} satisfies Record<string, Translation>;

export function StallConsignment({ id }: { id: number }) {
  const locale = useLocale();
  const t = useCopy(copy);
  const key = ["consignment", id];
  const live = useLiveView({ topic: "consignment", character: id }, key, true);
  const query = useQuery<Consignment>({
    queryKey: key,
    enabled: (query) => !live || query.state.data === undefined,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Consignment>(`/api/characters/${id}/consignment`, { signal }),
    refetchInterval: live ? false : 15000,
  });
  const frame = readableQueryData(query);
  const at = (time: number) => new Date(time * 1000).toLocaleString(locale);
  return <section className="panel stack">
    <h2>{t("title")}</h2>
    {!frame && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : !frame ? <p role="status">{t("loading")}</p>
      : frame.status !== "ready" ? <p role="status">{t(frame.status)}</p>
      : <>
        {frame.observed_at !== null && <p>{t("lastSeen", { time: at(frame.observed_at) })}</p>}
        {!frame.fresh && <p role="status">{t("stale")}</p>}
        {frame.items.length === 0 ? <p>{t("empty")}</p> : <div className="table-scroll"><table>
          <thead><tr><th scope="col">{t("item")}</th><th scope="col">{t("price")}</th><th scope="col">{t("state")}</th></tr></thead>
          <tbody>{frame.items.map((item) => (
            <tr key={item.id}>
              <th scope="row"><ItemCard
                item={{ ...item.details, name: item.name ?? t("model", { id: String(item.model) }),
                  name_known: item.name === null ? false : undefined,
                  model: item.model, quantity: item.quantity ?? undefined, total_gold: item.price }}
                label={item.name ?? t("model", { id: String(item.model) })}
                target={frame.cards ? { character: id, source: "consignment", index: item.id } : undefined}
              /></th>
              <td>{item.price == null ? t("unknownPrice") : BigInt(item.price).toLocaleString(locale)}</td>
              <td>{item.state === "unknown" ? t("unknownState", { code: String(item.native_state) }) : t(item.state)}
                {item.state === "listed" && item.expires_at !== null && <div>
                  <small>{t("expires", { time: at(item.expires_at) })}</small>
                </div>}
              </td>
            </tr>
          ))}</tbody>
        </table></div>}
      </>}
  </section>;
}
