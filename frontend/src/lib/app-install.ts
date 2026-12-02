type InstallResult = "ready" | "canceled" | "failed";

type InstallPrompt = Event & {
  prompt: () => Promise<unknown>;
  userChoice: Promise<{ outcome: "accepted" | "dismissed" }>;
};

type InstallOffer = Readonly<{
  available: boolean;
  installing: boolean;
  result: InstallResult | null;
}>;

export function installAction(offer: InstallOffer, appleMobile: boolean) {
  if (offer.result === "ready") return;
  if (offer.available || offer.installing) return "prompt";
  if (appleMobile) return "apple";
  if (offer.result === "canceled" || offer.result === "failed") return "browser";
}

export function isInstallPage(pathname: string): boolean {
  return !/^\/(?:shared|stream)(?:\/|$)/.test(pathname);
}

export function createInstallOffer(
  events: EventTarget,
  eligible: () => boolean,
  install?: () => Promise<unknown>,
) {
  let snapshot: InstallOffer = { available: !!install, installing: false, result: null };
  let prompt: InstallPrompt | undefined;
  const listeners = new Set<() => void>();

  function publish(changes: Partial<InstallOffer> = {}) {
    const next = { ...snapshot, ...changes };
    snapshot = { ...next, available: next.result !== "ready" && !!(install || prompt) };
    for (const listener of listeners) listener();
  }

  function ready() {
    prompt = undefined;
    publish({ installing: false, result: "ready" });
  }

  events.addEventListener("beforeinstallprompt", (event) => {
    if (!eligible() || snapshot.result === "ready") return;
    const offer = event as Partial<InstallPrompt>;
    if (typeof offer.prompt !== "function" || !offer.userChoice) return;
    event.preventDefault();
    prompt = event as InstallPrompt;
    publish();
  });
  events.addEventListener("appinstalled", ready);

  async function request() {
    if (!eligible() || !snapshot.available || snapshot.installing) return;
    const pendingPrompt = prompt;
    prompt = undefined;
    publish({ installing: true, result: null });
    let result: InstallResult = "failed";
    try {
      if (install) {
        await install();
        result = "ready";
      } else if (pendingPrompt) {
        await pendingPrompt.prompt();
        result = (await pendingPrompt.userChoice).outcome === "accepted" ? "ready" : "canceled";
      }
    } catch (error) {
      if (error instanceof DOMException && error.name === "AbortError") result = "canceled";
    }
    if (result === "ready") prompt = undefined;
    publish({ installing: false, result: snapshot.result === "ready" ? "ready" : result });
  }

  return {
    getSnapshot: () => snapshot,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
    request,
  };
}
