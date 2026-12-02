import { characterCopy } from "./character-copy.ts";
import { containerCopy, inventoryCopy } from "./inventory-copy.ts";
import { copyFor, type Locale, type Translation } from "./locale.ts";
import { profileEditorCopy } from "./profile-editor-copy.ts";
import { profileFieldCopy } from "./profile-field-copy.ts";

export const activityCopy = {
  loading: ["Loading character activity…", "Karakter etkinliği yükleniyor…", "Charakteraktivität wird geladen…", "Cargando actividad del personaje…", "Carregando atividade do personagem…"],
  waiting: ["Waiting for a report from this character.", "Bu karakterden rapor bekleniyor.", "Warte auf einen Bericht dieses Charakters.", "Esperando un informe de este personaje.", "Aguardando um relatório deste personagem."],
  observed: ["Observed", "Gözlem zamanı", "Beobachtet", "Observado", "Observado"],
  stale: ["Last observed · stale report", "Son gözlem · eski rapor", "Zuletzt beobachtet · veralteter Bericht", "Última observación · informe desactualizado", "Última observação · relatório desatualizado"],
  attack: profileFieldCopy["Attack pet"],
  transport: containerCopy.transport,
  pickup: containerCopy.pickup_pet,
  fellow: profileFieldCopy.Fellow,
  unknown: ["Unidentified", "Tanımlanamayan", "Unbekannt", "Sin identificar", "Não identificado"],
  unnamedPet: ["Unnamed pet", "Adsız evcil hayvan", "Unbenannter Begleiter", "Mascota sin nombre", "Mascote sem nome"],
  petModel: ["Model {name}", "Modeli {name}", "Modell {name}", "Modelo {name}", "Modelo {name}"],
  petAndTransport: ["Pet and transport", "Evcil hayvan ve binek", "Begleiter und Transport", "Mascota y transporte", "Mascote e transporte"],
  notSummoned: ["Not summoned", "Çağrılmadı", "Nicht gerufen", "Sin invocar", "Não invocado"],
  summonUnknown: ["Summon status unknown", "Çağrılma durumu bilinmiyor", "Beschwörungsstatus unbekannt", "Estado de invocación desconocido", "Estado da invocação desconhecido"],
  petTypeUncertain: [
    "phBot could not identify the type of a summoned pet.",
    "phBot çağrılmış bir evcil hayvanın türünü belirleyemedi.",
    "phBot konnte den Typ eines gerufenen Begleiters nicht erkennen.",
    "phBot no pudo identificar el tipo de una mascota invocada.",
    "O phBot não conseguiu identificar o tipo de um mascote invocado.",
  ],
  unavailable: profileEditorCopy.unavailable,
  slots: ["{used} / {total} slots", "{used} / {total} yuva", "{used} / {total} Plätze", "{used} / {total} espacios", "{used} / {total} espaços"],
  openPets: ["Open pets", "Evcil hayvanları aç", "Begleiter öffnen", "Abrir mascotas", "Abrir mascotes"],
  fellowClientless: ["Fellow skills cast only in clientless mode.", "Yoldaş becerileri yalnızca istemcisiz modda kullanılır.", "Gefährtenfertigkeiten werden nur ohne Spielclient eingesetzt.", "Las habilidades del compañero solo se lanzan en el modo sin cliente.", "As habilidades do companheiro só são usadas no modo sem cliente."],
  noPetReport: ["Pet data is unavailable for this report.", "Bu raporda evcil hayvan verisi kullanılamıyor.", "Dieser Bericht enthält keine Begleiterdaten.", "Los datos de mascotas no están disponibles en este informe.", "Os dados de mascotes estão indisponíveis neste relatório."],
  noAttack: ["No attack pet summoned.", "Saldırı hayvanı çağrılmadı.", "Kein Angriffsbegleiter gerufen.", "No se ha invocado una mascota de ataque.", "Nenhum mascote de ataque foi invocado."],
  noTransport: ["No transport summoned.", "Binek çağrılmadı.", "Kein Transport gerufen.", "No se ha invocado un transporte.", "Nenhum transporte foi invocado."],
  noPickup: ["No pickup pet summoned.", "Toplama hayvanı çağrılmadı.", "Kein Sammelbegleiter gerufen.", "No se ha invocado una mascota recolectora.", "Nenhum mascote coletor foi invocado."],
  noFellow: ["No fellow summoned.", "Yoldaş çağrılmadı.", "Kein Gefährte gerufen.", "No se ha invocado un compañero.", "Nenhum companheiro foi invocado."],
  noUnknown: ["No unidentified pets reported.", "Tanımlanamayan evcil hayvan raporlanmadı.", "Keine unbekannten Begleiter gemeldet.", "No se informaron mascotas sin identificar.", "Nenhum mascote não identificado foi informado."],
  level: characterCopy.levelBadge,
  health: ["HP {value}", "Can {value}", "LP {value}", "PV {value}", "PV {value}"],
  mounted: ["Mounted", "Binek üstünde", "Aufgesessen", "Montado", "Montado"],
  dismounted: ["Dismounted", "Binek dışında", "Abgesessen", "Desmontado", "Desmontado"],
  petType: ["Pet type", "Evcil hayvan türü", "Begleitertyp", "Tipo de mascota", "Tipo de mascote"],
  awaitingInventory: inventoryCopy.bagUnavailable,
  missingInventory: inventoryCopy.containerUnavailable,
} satisfies Record<string, Translation>;

export function petLabels(pet: { name: string | null; model_name?: string | null; code: string | null }, locale: Locale) {
  const t = copyFor(activityCopy, locale);
  const { name, model_name: modelName, code } = pet;
  return {
    name: name || modelName || code || t("unnamedPet"),
    model: name && modelName && name !== modelName ? t("petModel", { name: modelName }) : null,
  };
}
