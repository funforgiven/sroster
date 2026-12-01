import type { Translation } from "./locale";

export const inventorySortCopy = {
  sort: ["Sort", "Düzenle", "Sortieren", "Ordenar", "Ordenar"],
  retry: ["Retry receipt", "İşlem sonucunu yeniden sorgula", "Beleg erneut abrufen", "Volver a consultar la confirmación", "Consultar a confirmação novamente"],
  checking: ["Checking sort receipt…", "Düzenleme sonucu kontrol ediliyor…", "Sortierbeleg wird geprüft…", "Comprobando la confirmación de ordenación…", "Verificando a confirmação da ordenação…"],
  unavailable: ["Sort receipt unavailable.", "Düzenleme sonucu alınamadı.", "Sortierbeleg nicht verfügbar.", "La confirmación de ordenación no está disponible.", "Confirmação da ordenação indisponível."],
  queued: ["Waiting for phBot to pick up the sort.", "phBot’un düzenleme isteğini alması bekleniyor.", "Warte darauf, dass phBot den Sortierauftrag abholt.", "Esperando que phBot recoja la solicitud de ordenación.", "Aguardando o phBot receber a solicitação de ordenação."],
  dispatched: ["Waiting for phBot to acknowledge the sort.", "phBot’un düzenlemeyi onaylaması bekleniyor.", "Warte auf die Sortierbestätigung von phBot.", "Esperando que phBot confirme la ordenación.", "Aguardando o phBot confirmar a ordenação."],
  done: ["phBot accepted the sort. Watch the reported slots for changes.", "phBot düzenlemeyi kabul etti. Değişiklikleri rapordaki yuvalardan izle.", "phBot hat den Sortierauftrag angenommen. Prüfe die gemeldeten Plätze auf Änderungen.", "phBot aceptó la ordenación. Revisa los cambios en los espacios del inventario.", "O phBot aceitou a ordenação. Confira as mudanças nos espaços do inventário."],
  failed: ["phBot declined the sort.", "phBot düzenlemeyi reddetti.", "phBot hat den Sortierauftrag abgelehnt.", "phBot rechazó la ordenación.", "O phBot recusou a ordenação."],
  cancelled: ["The sort was cancelled before dispatch.", "Düzenleme isteği gönderilmeden iptal edildi.", "Der Sortierauftrag wurde vor dem Versand abgebrochen.", "La ordenación se canceló antes de enviarse.", "A ordenação foi cancelada antes do envio."],
  expired: ["The sort expired before phBot picked it up.", "phBot düzenleme isteğini almadan süre doldu.", "Der Sortierauftrag ist abgelaufen, bevor phBot ihn abgeholt hat.", "La ordenación caducó antes de que phBot la recogiera.", "A ordenação expirou antes que o phBot a recebesse."],
  unconfirmed: ["phBot did not acknowledge the sort. Check the bag before retrying.", "phBot düzenlemeyi onaylamadı. Yeniden denemeden önce çantayı kontrol et.", "phBot hat die Sortierung nicht bestätigt. Prüfe die Tasche vor einem erneuten Versuch.", "phBot no confirmó la ordenación. Revisa la bolsa antes de reintentar.", "O phBot não confirmou a ordenação. Confira a bolsa antes de tentar novamente."],
} satisfies Record<string, Translation>;
