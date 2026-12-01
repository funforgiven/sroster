import { marketCopy } from "./market-copy.ts";
import { shellCopy } from "./shell-copy.ts";
import type { Translation } from "./locale";

export const feedbackCopy = {
  send: ["Send feedback", "Geri bildirim gönder", "Feedback senden", "Enviar comentarios", "Enviar feedback"],
  received: ["Feedback received.", "Geri bildirim alındı.", "Feedback erhalten.", "Comentarios recibidos.", "Feedback recebido."],
  intro: ["The team can read the fields you submit in its private inbox. Add a contact only if you want a reply.", "Ekip gönderdiğin alanları özel gelen kutusunda okuyabilir. Yanıt istiyorsan iletişim bilgisi ekle.", "Das Team kann deine Angaben in seinem privaten Postfach lesen. Gib nur dann einen Kontakt an, wenn du eine Antwort möchtest.", "El equipo puede leer los datos enviados en su bandeja privada. Añade un contacto si quieres recibir una respuesta.", "A equipe pode ler os dados enviados na caixa de entrada privada. Adicione um contato se quiser receber uma resposta."],
  discord: ["The team also receives a Discord notice with a link to the inbox.", "Ekibe gelen kutusunun bağlantısını içeren bir Discord bildirimi de gider.", "Das Team erhält außerdem eine Discord-Benachrichtigung mit einem Link zum Postfach.", "El equipo también recibe un aviso de Discord con un enlace a la bandeja de entrada.", "A equipe também recebe um aviso no Discord com um link para a caixa de entrada."],
  unlockSend: ["Unlock your dashboard to send feedback.", "Geri bildirim göndermek için panelin kilidini aç.", "Entsperre dein Dashboard, um Feedback zu senden.", "Desbloquea el panel para enviar comentarios.", "Desbloqueie seu painel para enviar feedback."],
  category: ["What is it about?", "Konusu nedir?", "Worum geht es?", "¿De qué se trata?", "Qual é o assunto?"],
  choose: ["Pick one", "Bir seçenek seç", "Wähle eine Option", "Elige una opción", "Escolha uma opção"],
  whichPage: ["Which page? (optional)", "Hangi sayfa? (isteğe bağlı)", "Welche Seite? (optional)", "¿Qué página? (opcional)", "Qual página? (opcional)"],
  message: ["Message", "Mesaj", "Nachricht", "Mensaje", "Mensagem"],
  length: ["{count} / {limit} characters. Minimum {minimum}.", "{count} / {limit} karakter. En az {minimum}.", "{count} / {limit} Zeichen. Mindestens {minimum}.", "{count} / {limit} caracteres. Mínimo: {minimum}.", "{count} / {limit} caracteres. Mínimo: {minimum}."],
  contactOptional: ["Contact (optional)", "İletişim bilgisi (isteğe bağlı)", "Kontakt (optional)", "Contacto (opcional)", "Contato (opcional)"],
  contactPlaceholder: ["Discord name or email", "Discord adı veya e-posta", "Discord-Name oder E-Mail", "Nombre de Discord o correo", "Nome do Discord ou e-mail"],
  cancel: ["Cancel", "İptal", "Abbrechen", "Cancelar", "Cancelar"],
  sending: ["Sending…", "Gönderiliyor…", "Wird gesendet…", "Enviando…", "Enviando…"],
  close: ["Close", "Kapat", "Schließen", "Cerrar", "Fechar"],
  page: ["Page", "Sayfa", "Seite", "Página", "Página"],
  contact: ["Contact", "İletişim bilgisi", "Kontakt", "Contacto", "Contato"],
  openEntry: ["Open entry", "Kaydı aç", "Eintrag öffnen", "Abrir entrada", "Abrir registro"],
  unavailable: ["Feedback entry unavailable.", "Geri bildirim kaydı kullanılamıyor.", "Feedback-Eintrag nicht verfügbar.", "La entrada de comentarios no está disponible.", "Registro de feedback indisponível."],
  opening: ["Opening feedback inbox…", "Geri bildirim kutusu açılıyor…", "Feedback-Postfach wird geöffnet…", "Abriendo la bandeja de comentarios…", "Abrindo a caixa de feedback…"],
  signIn: ["Sign in to review feedback", "Geri bildirimleri incelemek için oturum aç", "Melde dich an, um Feedback anzusehen", "Inicia sesión para revisar los comentarios", "Entre para analisar o feedback"],
  unlockReview: ["Unlock your dashboard to review feedback.", "Geri bildirimleri incelemek için panelin kilidini aç.", "Entsperre dein Dashboard, um Feedback anzusehen.", "Desbloquea el panel para revisar los comentarios.", "Desbloqueie seu painel para analisar o feedback."],
  entry: ["Feedback entry", "Geri bildirim kaydı", "Feedback-Eintrag", "Entrada de comentarios", "Registro de feedback"],
  loading: ["Loading feedback…", "Geri bildirimler yükleniyor…", "Feedback wird geladen…", "Cargando comentarios…", "Carregando feedback…"],
  empty: ["No feedback on this page.", "Bu sayfada geri bildirim yok.", "Auf dieser Seite gibt es kein Feedback.", "No hay comentarios en esta página.", "Não há feedback nesta página."],
  pages: ["Feedback pages", "Geri bildirim sayfaları", "Feedback-Seiten", "Páginas de comentarios", "Páginas de feedback"],
  feedback: shellCopy.feedback,
  inbox: shellCopy.feedbackInbox,
  previous: marketCopy.previous,
  next: marketCopy.next,
} satisfies Record<string, Translation>;

export const feedbackCategories = {
  incorrect: ["Something here is wrong", "Buradaki bir bilgi yanlış", "Hier ist etwas falsch", "Hay algo incorrecto", "Algo está errado"],
  missing: ["Something is missing", "Bir şey eksik", "Es fehlt etwas", "Falta algo", "Algo está faltando"],
  idea: ["An idea for the site", "Site için bir fikir", "Eine Idee für die Website", "Una idea para el sitio", "Uma ideia para o site"],
  problem: ["The site misbehaved", "Site düzgün çalışmadı", "Die Website hat sich unerwartet verhalten", "El sitio no funcionó bien", "O site não funcionou direito"],
  translation: ["A translation", "Bir çeviri", "Eine Übersetzung", "Una traducción", "Uma tradução"],
  other: ["Something else", "Başka bir konu", "Etwas anderes", "Otro asunto", "Outro assunto"],
} satisfies Record<string, Translation>;

export const feedbackNoticeCopy = {
  not_configured: ["Inbox only", "Yalnızca gelen kutusunda", "Nur im Postfach", "Solo en la bandeja de entrada", "Apenas na caixa de entrada"],
  queued: ["Discord notice queued", "Discord bildirimi sıraya alındı", "Discord-Benachrichtigung in der Warteschlange", "Aviso de Discord en cola", "Aviso do Discord na fila"],
  sent: ["Discord notice sent", "Discord bildirimi gönderildi", "Discord-Benachrichtigung gesendet", "Aviso de Discord enviado", "Aviso do Discord enviado"],
  failed: ["Discord notice failed", "Discord bildirimi gönderilemedi", "Discord-Benachrichtigung fehlgeschlagen", "No se pudo enviar el aviso de Discord", "Falha ao enviar o aviso do Discord"],
  unconfirmed: ["Discord notice unconfirmed", "Discord bildirimi doğrulanmadı", "Discord-Benachrichtigung unbestätigt", "Aviso de Discord sin confirmar", "Aviso do Discord sem confirmação"],
  cancelled: ["Discord notice cancelled", "Discord bildirimi iptal edildi", "Discord-Benachrichtigung abgebrochen", "Aviso de Discord cancelado", "Aviso do Discord cancelado"],
  sending: ["Sending Discord notice", "Discord bildirimi gönderiliyor", "Discord-Benachrichtigung wird gesendet", "Enviando aviso de Discord", "Enviando aviso do Discord"],
} satisfies Record<string, Translation>;

export type FeedbackCategory = keyof typeof feedbackCategories;
export type FeedbackNotice = keyof typeof feedbackNoticeCopy;
