self.addEventListener("push", (event) => {
  let message = {};
  try {
    message = event.data?.json() ?? {};
  } catch {
    // A notification without structured data can still take the user to Alerts.
  }
  const title = typeof message.title === "string" ? message.title.slice(0, 100) : "Sroster alert";
  const body = typeof message.body === "string" ? message.body.slice(0, 180) : "Open Sroster to view your alerts.";
  const path = typeof message.path === "string"
    && (/^\/characters\/[1-9]\d{0,18}$/.test(message.path) || ["/alerts", "/notifications"].includes(message.path))
    ? message.path : "/alerts";
  event.waitUntil(self.registration.showNotification(title, { body, data: { path } }));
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
