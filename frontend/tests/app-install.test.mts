import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { createInstallOffer, installAction, isInstallPage } from "../src/lib/app-install.ts";
import { appInstallCopy } from "../src/lib/app-install-copy.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";

function promptEvent(
  outcome: "accepted" | "dismissed",
  prompt = async () => {},
) {
  return Object.assign(new Event("beforeinstallprompt", { cancelable: true }), {
    prompt,
    userChoice: Promise.resolve({ outcome }),
  });
}

test("installation is offered on the dashboard and leaves shared and stream views intact", async () => {
  for (const page of ["/", "/notes", "/characters/10", "/market"]) {
    assert.equal(isInstallPage(page), true);
  }
  for (const page of ["/shared", "/shared/", "/stream", "/stream/source"]) {
    assert.equal(isInstallPage(page), false);
  }

  const events = new EventTarget();
  let path = "/shared";
  let calls = 0;
  const offer = createInstallOffer(events, () => isInstallPage(path));
  const outside = promptEvent("accepted", async () => { calls += 1; });
  assert.equal(events.dispatchEvent(outside), true);
  assert.equal(offer.getSnapshot().available, false);
  await offer.request();
  assert.equal(calls, 0);

  path = "/";
  const inside = promptEvent("accepted", async () => { calls += 1; });
  assert.equal(events.dispatchEvent(inside), false);
  assert.equal(offer.getSnapshot().available, true);
  assert.equal(calls, 0);
  path = "/stream";
  await offer.request();
  assert.equal(calls, 0);
  path = "/";
  await offer.request();
  assert.equal(calls, 1);
  assert.deepEqual(offer.getSnapshot(), { available: false, installing: false, result: "ready" });
});

test("a legacy prompt is consumed once and a new offer can arrive after dismissal", async () => {
  const events = new EventTarget();
  const offer = createInstallOffer(events, () => true);
  assert.equal(installAction(offer.getSnapshot(), false), undefined);
  assert.equal(installAction(offer.getSnapshot(), true), "apple");
  const hold = Promise.withResolvers<void>();
  let calls = 0;
  events.dispatchEvent(promptEvent("dismissed", async () => {
    calls += 1;
    await hold.promise;
  }));

  const request = offer.request();
  assert.equal(calls, 1);
  assert.equal(offer.getSnapshot().installing, true);
  assert.equal(installAction(offer.getSnapshot(), false), "prompt");
  await offer.request();
  hold.resolve();
  await request;
  assert.equal(offer.getSnapshot().result, "canceled");
  assert.equal(offer.getSnapshot().available, false);
  assert.equal(installAction(offer.getSnapshot(), false), "browser");
  assert.equal(installAction(offer.getSnapshot(), true), "apple");
  await offer.request();
  assert.equal(calls, 1);

  events.dispatchEvent(promptEvent("accepted"));
  assert.equal(installAction(offer.getSnapshot(), false), "prompt");
  await offer.request();
  assert.equal(offer.getSnapshot().result, "ready");
  assert.equal(offer.getSnapshot().available, false);
  assert.equal(installAction(offer.getSnapshot(), true), undefined);
});

test("a failed one-time install attempt leaves localized browser help and accepts a fresh prompt", async () => {
  const events = new EventTarget();
  const offer = createInstallOffer(events, () => true);
  events.dispatchEvent(promptEvent("dismissed", async () => { throw new DOMException("Unavailable", "InvalidStateError"); }));
  await offer.request();
  assert.equal(offer.getSnapshot().result, "failed");
  assert.equal(installAction(offer.getSnapshot(), false), "browser");
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(appInstallCopy, locale);
    assert.equal(new Set([t("install"), t("help"), t("apple"), t("browser"), t("failed")]).size, 5);
    assert.ok(t("browser").includes("Sroster"));
  }
  events.dispatchEvent(promptEvent("accepted"));
  assert.equal(installAction(offer.getSnapshot(), false), "prompt");
  await offer.request();
  assert.equal(installAction(offer.getSnapshot(), false), undefined);
});

test("native install takes precedence and stays available after an abort", async () => {
  const events = new EventTarget();
  let attempts = 0;
  let fallbackCalls = 0;
  const offer = createInstallOffer(events, () => true, async () => {
    attempts += 1;
    if (attempts === 1) throw new DOMException("Aborted", "AbortError");
  });
  events.dispatchEvent(promptEvent("accepted", async () => { fallbackCalls += 1; }));

  await offer.request();
  assert.deepEqual(offer.getSnapshot(), { available: true, installing: false, result: "canceled" });
  await offer.request();
  assert.deepEqual(offer.getSnapshot(), { available: false, installing: false, result: "ready" });
  assert.equal(attempts, 2);
  assert.equal(fallbackCalls, 0);
});

test("browser-menu installation wins over a pending in-page result", async () => {
  const events = new EventTarget();
  const hold = Promise.withResolvers<void>();
  const offer = createInstallOffer(events, () => true);
  events.dispatchEvent(promptEvent("dismissed", () => hold.promise));
  const request = offer.request();
  events.dispatchEvent(new Event("appinstalled"));
  assert.deepEqual(offer.getSnapshot(), { available: false, installing: false, result: "ready" });
  hold.resolve();
  await request;
  assert.deepEqual(offer.getSnapshot(), { available: false, installing: false, result: "ready" });
});

test("the manifest and launcher icons open the same-origin app root", async () => {
  const manifest = JSON.parse(await readFile(new URL("../public/app.webmanifest", import.meta.url), "utf8"));
  const html = await readFile(new URL("../index.html", import.meta.url), "utf8");
  assert.equal(manifest.id, "/");
  assert.equal(manifest.scope, "/");
  assert.equal(manifest.start_url, "/");
  assert.equal(manifest.display, "standalone");
  assert.deepEqual(Object.keys(manifest.description_localized), ["en", "tr", "de", "es", "pt-BR"]);
  assert.equal(manifest.description_localized.en, manifest.description);
  assert.ok(Object.values(manifest.description_localized).every((label) => typeof label === "string" && label.trim()));
  assert.match(html, /rel="manifest" href="\/app\.webmanifest"/);
  assert.match(html, /rel="apple-touch-icon" href="\/app-icons\/sroster-180\.png"/);
  for (const size of [180, 192, 512]) {
    const icon = `/app-icons/sroster-${size}.png`;
    if (size !== 180) {
      assert.ok(manifest.icons.some((entry: { src: string; sizes: string }) =>
        entry.src === icon && entry.sizes === `${size}x${size}`));
    }
    const png = await readFile(new URL(`../public${icon}`, import.meta.url));
    assert.equal(png.subarray(0, 8).toString("hex"), "89504e470d0a1a0a");
    assert.equal(png.readUInt32BE(16), size);
    assert.equal(png.readUInt32BE(20), size);
  }
});
