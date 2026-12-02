const fallbackNotifications = {
  en: ["Sroster alert", "Open Sroster to view your alerts."],
  tr: ["Sroster uyarısı", "Uyarılarını görmek için Sroster’ı aç."],
  de: ["Sroster-Warnung", "Öffne Sroster, um deine Warnungen anzusehen."],
  es: ["Alerta de Sroster", "Abre Sroster para ver tus alertas."],
  "pt-BR": ["Alerta do Sroster", "Abra o Sroster para ver seus alertas."],
};

function notificationLanguage(tag) {
  if (typeof tag !== "string") return undefined;
  const base = tag.toLowerCase().split("-")[0];
  if (base === "pt") return "pt-BR";
  return Object.hasOwn(fallbackNotifications, base) ? base : undefined;
}

function notificationPath(path) {
  if (path === "/alerts" || path === "/notifications") return path;
  const match = typeof path === "string" && /^\/characters\/([1-9]\d{0,18})$/.exec(path);
  return match && match[0] === path && BigInt(match[1]) <= 9223372036854775807n ? path : "/alerts";
}

self.addEventListener("push", (event) => {
  let message = {};
  try {
    message = event.data?.json() ?? {};
  } catch {
    // A notification without structured data can still take the user to Alerts.
  }
  const hasText = typeof message.title === "string" || typeof message.body === "string";
  const browserLanguage = () => (self.navigator.languages ?? [self.navigator.language])
    .map(notificationLanguage).find(Boolean);
  const lang = notificationLanguage(message.lang) ?? (hasText ? "en" : browserLanguage()) ?? "en";
  const [fallbackTitle, fallbackBody] = fallbackNotifications[lang];
  const title = typeof message.title === "string" ? message.title.slice(0, 100) : fallbackTitle;
  const body = typeof message.body === "string" ? message.body.slice(0, 180) : fallbackBody;
  const path = notificationPath(message.path);
  event.waitUntil(self.registration.showNotification(title, { body, lang, data: { path } }));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const target = new URL(notificationPath(event.notification.data?.path), self.location.origin).href;
  event.waitUntil((async () => {
    const windows = await self.clients.matchAll({ type: "window", includeUncontrolled: true }).catch(() => []);
    const exact = windows.find(({ url }) => url === target);
    const focused = await exact?.focus().catch(() => null);
    if (!focused) await self.clients.openWindow(target);
  })());
});
