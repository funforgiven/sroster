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
  const path = typeof message.path === "string"
    && (/^\/characters\/[1-9]\d{0,18}$/.test(message.path) || ["/alerts", "/notifications"].includes(message.path))
    ? message.path : "/alerts";
  event.waitUntil(self.registration.showNotification(title, { body, lang, data: { path } }));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const path = event.notification.data?.path;
  const target = new URL(
    typeof path === "string" && (/^\/characters\/[1-9]\d{0,18}$/.test(path) || ["/alerts", "/notifications"].includes(path))
      ? path : "/alerts",
    self.location.origin,
  ).href;
  event.waitUntil((async () => {
    const windows = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    const exact = windows.find((client) => client.url === target);
    if (exact) {
      await exact.focus();
    } else {
      const open = windows.find((client) => new URL(client.url).origin === self.location.origin);
      if (open) {
        const navigated = await open.navigate(target).catch(() => null);
        if (navigated) {
          await navigated.focus();
          return;
        }
      }
      await self.clients.openWindow(target);
    }
  })());
});
