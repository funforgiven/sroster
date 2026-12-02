import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { accountCopy, deletionWord } from "../src/lib/account-copy.ts";
import { activityCopy, petLabels } from "../src/lib/activity-copy.ts";
import { appearanceDraftUpdate, type AppearanceDraft } from "../src/lib/appearance-draft.ts";
import type { Appearance } from "../src/lib/appearance.ts";
import { characterCopy } from "../src/lib/character-copy.ts";
import { characterGroups, characterPanels, parseCharacterPanel } from "../src/lib/character-panels.ts";
import { alertAge, alertCopy, alertGroupCopy, alertKindCopy, alertKindLabel, alertLocation, alertTitle,
  alertUnreadBadge, describeDeathAlert, disconnectAlertContent, quietHoursCopy } from "../src/lib/alert-copy.ts";
import { deliveryCopy, deliveryStateCopy, deliveryStateLabel, discordCopy, pushCopy } from "../src/lib/alert-delivery-copy.ts";
import { allChatCategories } from "../src/lib/chat-categories.ts";
import { chatCategoryCopy, chatCopy, chatReceiptCopy } from "../src/lib/chat-copy.ts";
import { chatSendChannels } from "../src/lib/chat-crypto.ts";
import { combatCopy, combatModelLabel, combatTargetHealth } from "../src/lib/combat-copy.ts";
import { commerceCopy } from "../src/lib/commerce-copy.ts";
import { commandActionCopy, commandStatusCopy, consoleCopy, consoleLogCategories, nativeLogCopy } from "../src/lib/console-copy.ts";
import { travelDescription } from "../src/lib/commands.ts";
import { consoleMessage, type ConsoleEntry } from "../src/lib/console-events.ts";
import { eventDetailCopy, eventFilterCopy, eventKindCopy, historyCopy, historyItemCopy } from "../src/lib/history-copy.ts";
import { deathRecapCopy, recapAge, recapMonsterLabels, recapThreatHint } from "../src/lib/death-recap-copy.ts";
import { expiryWarningCopy } from "../src/lib/expiry-warning-copy.ts";
import { feedbackCategories, feedbackCopy, feedbackNoticeCopy } from "../src/lib/feedback.ts";
import { grantAccessLabel, grantPermissionSummary, grantPresets, permissionCopy, presetCopy } from "../src/lib/grant-permissions.ts";
import { goldComponentHelp, goldPreferencesCopy } from "../src/lib/gold-preferences-copy.ts";
import { gameplayCopy, reverseCopy, reverseDestination, reverseDestinationCopy } from "../src/lib/gameplay-copy.ts";
import { formatHistoryDay, historyDayParam, localDay, offsetHistoryDay } from "../src/lib/history-day.ts";
import { describe, eventKindLabel, eventKinds, levelDuration, type HistoryEvent } from "../src/lib/history-events.ts";
import { dailyCopy, goldHistoryCopy, guildStorageCopy } from "../src/lib/history-measurement-copy.ts";
import { containerCopy, containerTabCopy, inventoryCopy } from "../src/lib/inventory-copy.ts";
import { equipmentHandValue, equipmentSlotCopy, equipmentSlotItemLabel } from "../src/lib/equipment-slot-copy.ts";
import { inventorySortCopy } from "../src/lib/inventory-sort-copy.ts";
import { itemSearchCopy } from "../src/lib/item-search-copy.ts";
import { admissionCopy, installationCopy, installationStatusCopy } from "../src/lib/installation-copy.ts";
import { itemPictureCopy, pictureItemName } from "../src/lib/item-picture-copy.ts";
import { layoutCopy, layoutEditorCopy, layoutLabels, overviewBlockCopy, overviewTileCopy, rosterBlockCopy } from "../src/lib/layout-copy.ts";
import { copyFor, localeNames, relativeAge, type Locale } from "../src/lib/locale.ts";
import { mapActorPositionLabel, mapCopy, mapEventCopy, mapPointFormatter, mapRadarCopy, mapWaypointLabel } from "../src/lib/map-copy.ts";
import { marketCopy, marketEmptyState } from "../src/lib/market-copy.ts";
import { masteryCopy } from "../src/lib/mastery-copy.ts";
import { notesCopy, reminderDescription } from "../src/lib/notes-copy.ts";
import { overlayCopy } from "../src/lib/overlay-copy.ts";
import { pickFacetCopy, pickFacetLabel, pickFilterCopy } from "../src/lib/pick-filter-copy.ts";
import { identifiablePetCargo, observedPetPresence, type PetKind } from "../src/lib/pet-observations.ts";
import { preferenceCopy } from "../src/lib/preference-copy.ts";
import { profileEditorCopy } from "../src/lib/profile-editor-copy.ts";
import { profileFieldCopy, profileFieldLabel } from "../src/lib/profile-field-copy.ts";
import { formatProfileBackupDate, profileBackupCopy, trainingConditionCopy,
  trainingScriptCopy } from "../src/lib/profile-workflow-copy.ts";
import { questCopy } from "../src/lib/quest-copy.ts";
import { requestErrorCopy } from "../src/lib/request-error-copy.ts";
import { requestErrorText } from "../src/lib/request-errors.ts";
import { isPublicSection, publicFactCopy, publicFacts, publicFactValue, publicLinkCopy, publicSectionCopy, publicSectionHelp } from "../src/lib/public-character-copy.ts";
import { formatRouteDuration, formatRouteFareCount, routeCopy, routeStatusCopy } from "../src/lib/route-copy.ts";
import { rosterCopy } from "../src/lib/roster-copy.ts";
import { rosterColumnCopy, rosterTableCopy, travelCopy } from "../src/lib/roster-table-copy.ts";
import { scheduleClock, scheduleCopy, scheduleOccurrence, schedulePreset, scheduleRecurrence, weekdayName } from "../src/lib/schedule-copy.ts";
import { stallCategoryCopy, stallCopy } from "../src/lib/stall-copy.ts";
import { standaloneConditionCopy } from "../src/lib/standalone-condition-copy.ts";
import { durationCopy, grantDurations, presetHelp, sharingCopy } from "../src/lib/sharing-copy.ts";
import { shellCopy } from "../src/lib/shell-copy.ts";
import { guildDonationCopy, guildInviteCopy, guildReceiptKey, partyListCopy,
  partyMemberActionCopy } from "../src/lib/social-action-copy.ts";
import { academyRoleCopy, guildAuthorityCopy, partyVitalPercent, socialCopy, socialNumber } from "../src/lib/social-copy.ts";
import { statisticsCopy } from "../src/lib/statistics-copy.ts";
import { taxiTimeLabel } from "../src/lib/taxi-time.ts";
import { formatStatistics, formatStatisticsHour } from "../src/lib/statistics-format.ts";
import { trainingAreaCopy, trainingCoordinate } from "../src/lib/training-area-copy.ts";
import { trainingFlowerCopy } from "../src/lib/training-flower-copy.ts";
import { hudCopy, monsterRankCopy } from "../src/world3d/hud-copy.ts";
import { viewerSettingsCopy } from "../src/world3d/settings-copy.ts";
import { viewerCopy, viewerInventoryCopy } from "../src/world3d/viewer-copy.ts";

function placeholders(message: string) {
  return [...message.matchAll(/\{[a-zA-Z]+\}/g)].map(([token]) => token).sort();
}

test("named route deletion keeps the exact saved name in every locale", () => {
  const name = "İpek Yolu {name}";
  const labels = (Object.keys(localeNames) as Locale[]).map((locale) =>
    copyFor(routeCopy, locale)("deleteNamedScript", { name }));
  assert.equal(new Set(labels).size, 5);
  assert.ok(labels.every((label) => label.includes(name)));
});

test("profile workflow copy preserves native targets, script names and filename dates", () => {
  const locales = Object.keys(localeNames) as Locale[];
  for (const dictionary of [trainingScriptCopy, trainingConditionCopy, profileBackupCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, locales.length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  for (const locale of locales) {
    const script = copyFor(trainingScriptCopy, locale);
    const training = copyFor(trainingConditionCopy, locale);
    const backup = copyFor(profileBackupCopy, locale);
    const native = { character: "GökKılıcı", area: "İpek Yolu", profile: "Gece {area}", script: "Rota 01" };
    for (const key of ["assignPrompt", "copyPrompt"] as const) {
      for (const value of Object.values(native)) assert.ok(script(key, native).includes(value));
    }
    assert.ok(script("currentScript", native).includes(native.script));
    assert.ok(training("replacePrompt", { oldLevel: "89", oldArea: "Before", level: "90", area: native.area }).includes(native.area));
    assert.notEqual(training("empty"), training("unavailable"));
    assert.equal(formatProfileBackupDate("2024-02-29", locale), new Intl.DateTimeFormat(locale, {
      dateStyle: "medium", timeZone: "UTC",
    }).format(new Date(Date.UTC(2024, 1, 29))));
    assert.equal(formatProfileBackupDate("2023-02-29", locale), "2023-02-29");
    assert.notEqual(backup("empty"), backup("unavailable"));
    assert.ok(backup("prompt", { date: "2024-02-29", source: native.profile, destination: "Default",
      character: native.character, server: "Legion" }).includes(native.profile));
  }
});

test("Social action reviews and receipts keep native targets and show every status in each language", () => {
  const locales = Object.keys(localeNames) as Locale[];
  for (const dictionary of [guildInviteCopy, guildDonationCopy, partyListCopy, partyMemberActionCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, locales.length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  const names = { character: "GökKılıcı", guild: "İstanbul {character}", player: "Süvari" };
  for (const locale of locales) {
    const invite = copyFor(guildInviteCopy, locale);
    const donation = copyFor(guildDonationCopy, locale);
    const party = copyFor(partyListCopy, locale);
    const count = (1200).toLocaleString(locale);
    for (const value of Object.values(names)) assert.ok(invite("prompt", names).includes(value));
    assert.ok(donation("prompt", { ...names, count }).includes(count));
    assert.ok(party("review", { action: "Rule", character: names.character, server: "Özel", profile: "Gece" }).includes("Gece"));
    for (const text of [invite, donation]) {
      assert.notEqual(text(guildReceiptKey("queued")), text(guildReceiptKey("dispatched")));
      assert.notEqual(text(guildReceiptKey("done")), text(guildReceiptKey("unconfirmed")));
      assert.equal(text(guildReceiptKey("title")), text("unavailable"));
      assert.equal(text(guildReceiptKey(undefined)), text("receiptWaiting"));
    }
  }
});

test("Social roster copy covers every locale and retains native identity and measurement units", () => {
  const locales = Object.keys(localeNames) as Locale[];
  for (const dictionary of [socialCopy, guildAuthorityCopy, academyRoleCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, locales.length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  for (const locale of locales) {
    const text = copyFor(socialCopy, locale);
    assert.ok(text("observedPlayer", { name: "GökKılıcı {role}" }).includes("GökKılıcı {role}"));
    assert.ok(text("region", { id: "32769" }).includes("32769"));
    assert.notEqual(text("nearbyUnavailable"), text("noNearbyPlayers"));
    assert.equal(partyVitalPercent(7, locale), new Intl.NumberFormat(locale, { style: "percent" }).format(0.7));
    assert.equal(taxiTimeLabel(null, 8, locale), "—");
    assert.equal(taxiTimeLabel(0, null, locale), text("taxiTimeExpired"));
    assert.equal(taxiTimeLabel(8, 8, locale), text("taxiTimeEstimatedExpired"));
    assert.equal(taxiTimeLabel(62, 2, locale), [
      new Intl.NumberFormat(locale, { style: "unit", unit: "minute", unitDisplay: "narrow" }).format(1),
      new Intl.NumberFormat(locale, { style: "unit", unit: "second", unitDisplay: "narrow" }).format(0),
    ].join(" "));
  }
  assert.equal(socialNumber(1264.5, "de"), "1.264,5");
  assert.equal(socialNumber(null, "de"), "—");
});

test("roster columns, selection and command confirmations cover every language", () => {
  const columns = readFileSync(new URL("../../backend/src/organization/columns.rs", import.meta.url), "utf8")
    .match(/const AVAILABLE:[\s\S]+?= &\[([^\]]+)\];/)?.[1] ?? "";
  assert.deepEqual(Object.keys(rosterColumnCopy), [...columns.matchAll(/"([^"]+)"/g)].map(([, key]) => key));
  for (const dictionary of [rosterColumnCopy, rosterTableCopy, travelCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.equal(travelDescription("return_to_town", 1, "tr"), "Bir dönüş parşömeni kullanılsın mı?");
  assert.equal(travelDescription("disconnect", 6, "pt-BR"), "Desconectar todos os 6 personagens do jogo?");
  assert.equal(copyFor(rosterTableCopy, "de")("pickCharacter", { name: "Rooftrollen", server: "Legion" }), "Rooftrollen auf Legion auswählen");
});

test("layout copy keeps titles, block identity and audiences available in every locale", () => {
  for (const dictionary of [layoutCopy, layoutEditorCopy, overviewBlockCopy, overviewTileCopy, rosterBlockCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  const t = copyFor(layoutCopy, "tr");
  assert.equal(t("previewTitle", { name: "Legion {name}" }), "Legion {name} düzenini önizle");
  assert.equal(t("linkOnly"), "Yalnızca bağlantıyla");
  const labelError = "Use a title and a public author name of 1 to 80 characters.";
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const sharing = copyFor(layoutCopy, locale);
    assert.equal(new Set([sharing("sharingChanged"), sharing("reviewLatestSharing"), sharing("sourceUnavailable")]).size, 3);
    assert.deepEqual(requestErrorText(labelError, locale), {
      text: copyFor(requestErrorCopy, locale)(labelError), locale,
    });
  }
  assert.equal(copyFor(overviewBlockCopy, "pt-BR")("now"), "Agora");
  assert.deepEqual(Object.keys(layoutLabels(rosterBlockCopy, "tr")), Object.keys(layoutLabels(rosterBlockCopy, "de")));
  assert.equal(copyFor(layoutEditorCopy, "es")("copiedOverview", { name: "Legion" }), "Copia de Legion");
});

test("standalone condition picker labels and row validation cover every locale", () => {
  const numberedKeys = ["conditionNumber", "actionNumber", "missingTime", "missingPredicate",
    "missingAction", "missingScript", "missingFunction"] as const;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(standaloneConditionCopy, locale);
    const number = (12).toLocaleString(locale);
    const messages = numberedKeys.map((key) => t(key, { number }));
    assert.equal(new Set(messages).size, messages.length);
    assert.ok(messages.every((message) => message.includes(number) && !message.includes("{number}")));
    const field = t("conditionNumber", { number });
    assert.ok(t("searchOptions", { field }).includes(field));
    assert.ok(t("noMatchingOptions").trim());
    assert.notEqual(t("ruleChoicesChanged"), t("changed"));
    const nativeName = "İtem of Light";
    const count = (2048).toLocaleString(locale);
    const threshold = t("item_count", { item: nativeName, count });
    assert.ok(threshold.includes(nativeName) && threshold.includes(count));
    assert.ok(t("greaterThan").includes(">"));
    const max = (0xffff_ffff).toLocaleString(locale);
    assert.ok(t("invalidItemCount", { number, max }).includes(max));
    assert.ok(t("invalidItemName", { number }).includes(number));
    assert.ok([t("itemCountLabel"), t("countField"), t("itemField")].every((message) => message.trim()));
  }
});

test("Pick Filter localizes all backend facet and EZ group labels and keeps unknown labels intact", () => {
  const facets = readFileSync(new URL("../../backend/src/pick_rules/facets.rs", import.meta.url), "utf8")
    .split("pub(super) fn supported")[0];
  const ez = readFileSync(new URL("../../backend/src/pick_rules/ez.rs", import.meta.url), "utf8")
    .split("fn label(self)")[1].split("pub(super) fn flags")[0];
  const labels = new Set([...facets.matchAll(/\(\w+, "([^"]+)"/g), ...ez.matchAll(/=> "([^"]+)"/g)].map(([, label]) => label));
  assert.deepEqual(Object.keys(pickFacetCopy).sort(), [...labels].sort());
  for (const dictionary of [pickFacetCopy, pickFilterCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.equal(pickFacetLabel("CH Heavy", "tr"), "Çin ağır zırhı");
  assert.equal(pickFacetLabel("Materials", "pt-BR"), "Materiais");
  assert.equal(pickFacetLabel("Future group", "es"), "Future group");
  assert.equal(copyFor(pickFilterCopy, "de")("soundChange", { name: "Rare.wav" }), "Ton → Rare.wav");
});

test("quest and pet copy keeps native names, IDs and values available in every locale", () => {
  for (const dictionary of [questCopy, activityCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.equal(copyFor(questCopy, "es")("selectQuest", { name: "Lost Soldier", id: "5750" }), "Seleccionar Lost Soldier (5750)");
  assert.equal(copyFor(questCopy, "de")("range", { from: "1.001", to: "1.050", total: "1.202" }), "1.001–1.050 von 1.202");
  assert.equal(copyFor(activityCopy, "pt-BR")("slots", { used: "2", total: "28" }), "2 / 28 espaços");
});

test("pet model labels preserve the separate native instance name in all five languages", () => {
  const model = "Sessiz Maymun $& {name}";
  const named = { name: "Aster 교", code: "COS_P_TEST", model_name: model };
  const modelLabels = { en: `Model ${model}`, tr: `Modeli ${model}`, de: `Modell ${model}`,
    es: `Modelo ${model}`, "pt-BR": `Modelo ${model}` } satisfies Record<Locale, string>;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    assert.deepEqual(petLabels(named, locale), { name: named.name, model: modelLabels[locale] });
    assert.deepEqual(petLabels({ ...named, name: null }, locale), { name: model, model: null });
    assert.deepEqual(petLabels({ ...named, name: model }, locale), { name: model, model: null });
    assert.deepEqual(petLabels({ name: null, code: named.code }, locale), { name: named.code, model: null });
    assert.equal(petLabels({ name: null, code: null }, locale).name, copyFor(activityCopy, locale)("unnamedPet"));
  }
});

test("pet views keep unidentified summons, empty groups and unavailable cargo distinct", () => {
  const rows = (...kinds: PetKind[]) => kinds.map((kind) => ({ kind }));
  const transportKinds = ["horse", "transport"] as const;
  const partial = rows("pick", "unknown");
  assert.equal(observedPetPresence(undefined, partial, ["pick"]), true);
  assert.equal(observedPetPresence(undefined, partial, transportKinds), null);
  assert.equal(observedPetPresence(undefined, rows("horse"), transportKinds), true);
  assert.equal(observedPetPresence(undefined, [], transportKinds), false);
  assert.equal(observedPetPresence(undefined, null, transportKinds), null);
  assert.equal(observedPetPresence(null, rows("horse"), transportKinds), null);
  assert.equal(identifiablePetCargo(rows("horse"), "transport"), false);
  assert.equal(identifiablePetCargo(partial, "pick"), false);
  assert.equal(identifiablePetCargo(rows("pick", "pick"), "pick"), false);
  assert.equal(identifiablePetCargo(rows("pick", "horse"), "pick"), true);
  assert.equal(identifiablePetCargo(rows("horse", "transport"), "transport"), true);
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(activityCopy, locale);
    assert.equal(new Set([t("summonUnknown"), t("notSummoned"), t("unavailable"), t("petTypeUncertain")]).size, 4);
    assert.ok(t("slots", { used: (0).toLocaleString(locale), total: (28).toLocaleString(locale) }).startsWith("0 / 28"));
  }
});

test("mastery automation labels preserve native spell names and use full review messages", () => {
  for (const [key, entries] of Object.entries(masteryCopy)) {
    assert.equal(entries.length, Object.keys(localeNames).length, key);
    for (const text of entries) {
      assert.ok(text.trim(), key);
      assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
    }
  }
  assert.equal(copyFor(masteryCopy, "tr")("inContext", { name: "Fire Shield", context: "Flame" }), "Flame içinde Fire Shield");
  assert.equal(copyFor(masteryCopy, "de")("gapChange", { before: "2", after: "4" }), "Stufenabstand 2 → 4");
});

test("3D settings translate tab labels, graphics support, help and duration placeholders", () => {
  for (const [key, entries] of Object.entries(viewerSettingsCopy)) {
    assert.equal(entries.length, Object.keys(localeNames).length, key);
    for (const text of entries) {
      assert.ok(text.trim(), key);
      assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
    }
  }
  const t = copyFor(viewerSettingsCopy, "tr");
  assert.equal(t("graphicsQuality"), "Grafik kalitesi");
  assert.equal(t("minutes", { count: "15" }), "15 dakika");
  assert.equal(copyFor(viewerSettingsCopy, "pt-BR")("noWebgl"), "WebGL2 indisponível");
});

test("admission controls and vitals captions preserve local installation and character identity", () => {
  for (const [key, entries] of Object.entries(admissionCopy)) {
    assert.equal(entries.length, Object.keys(localeNames).length, key);
    for (const text of entries) {
      assert.ok(text.trim(), key);
      assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
    }
  }
  assert.equal(copyFor(admissionCopy, "pt-BR")("revoked", { name: "Gorgonzola" }), "Gorgonzola (revogada)");
  assert.equal(copyFor(mapCopy, "es")("liveVitals", { name: "Rooftrollen" }), "Datos vitales en directo de Rooftrollen");
});

test("character command copy localizes confirmations and receipts while keeping native destinations", () => {
  for (const dictionary of [gameplayCopy, reverseCopy, reverseDestinationCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.equal(reverseDestination("last_death", undefined, "de"), "Letzter Todesort");
  assert.equal(reverseDestination("place", "Donwhang", "tr"), "Donwhang");
  assert.equal(reverseDestination("unknown", undefined, "es"), "Regreso inverso");
  assert.equal(copyFor(gameplayCopy, "pt-BR")("changeProfile", { name: "Trader {name}" }), "Alterar perfil para Trader {name}");
});

test("Reverse Return distinguishes unavailable party data and keeps native place names in accessible labels", () => {
  const place = "İzmir {Bölge}";
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const copy = copyFor(reverseCopy, locale);
    assert.notEqual(copy("partyUnavailable"), copy("noParty"), locale);
    assert.notEqual(copy("scrollStatusUnavailable"), copy("noScroll"), locale);
    assert.ok(copy("changePlace", { place }).includes(place), locale);
  }
  assert.equal(copyFor(reverseCopy, "de")("changePlace", { place }), `Ort ändern: ${place}`);
  assert.equal(copyFor(reverseCopy, "pt-BR")("partyUnavailable"), "Os destinos de grupo estão indisponíveis.");
});

test("stall rules and publication copy cover the current backend category identifiers", () => {
  const category = readFileSync(new URL("../../backend/src/stall_rules.rs", import.meta.url), "utf8")
    .match(/enum Category \{([^}]+)\}/)?.[1] ?? "";
  assert.deepEqual(Object.keys(stallCategoryCopy), category.split(",").map((value) => value.trim().toLowerCase()));
  for (const dictionary of [stallCopy, stallCategoryCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.equal(copyFor(stallCopy, "de")("itemOne", { count: "1" }), "1 Gegenstand");
});

test("Town and Trade captions preserve purchase targets and localize numeric limits", () => {
  for (const [key, entries] of Object.entries(commerceCopy)) {
    assert.equal(entries.length, Object.keys(localeNames).length, key);
    for (const text of entries) {
      assert.ok(text.trim(), key);
      assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
    }
  }
  assert.equal(copyFor(commerceCopy, "tr")("editItem", { name: "HP Recovery Potion", id: "365" }), "HP Recovery Potion (365) eşyasını düzenle");
  assert.equal(copyFor(commerceCopy, "de")("buyLimit", { limit: "100.000" }), "Gib ganze Zahlen von 0 bis 100.000 ein.");
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(commerceCopy, locale);
    assert.notEqual(t("shopUnavailable"), t("allShops"));
    assert.equal(new Set([t("shopNotReported"), t("noGoods"), t("noGoodsSource"), t("noGoodsMatch")]).size, 4);
  }
});

test("training area and map copy preserves region IDs and coordinate paste syntax", () => {
  for (const dictionary of [trainingAreaCopy, trainingFlowerCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(trainingAreaCopy, locale);
    assert.equal(new Set([t("nearbySightings"), t("spawnLocations"), t("loadingSpawns"), t("noSpawns")]).size, 4);
  }
  const t = copyFor(trainingAreaCopy, "de");
  assert.equal(t("regionPosition", { id: "32769", x: "1.234,5", y: "450", z: "82" }), "Region 32769 · X 1.234,5 · Y 450 · Z 82");
  assert.ok(t("coordinateHelp").includes("region,X,Y,Z"));
  assert.equal(trainingCoordinate(1234.5678, "de", 1), "1.234,6");
  const flower = copyFor(trainingFlowerCopy, "es");
  assert.equal(flower("selectSpot", { number: "2", id: "32769" }), "Elige una ubicación para la flor 2 en la región 32769.");
});

test("3D HUD, consent, overlays and native rank mappings cover every language", () => {
  for (const dictionary of [hudCopy, monsterRankCopy, viewerCopy, viewerInventoryCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.equal(copyFor(hudCopy, "es")("destinationCount", { count: "2" }), "2 destinos");
  assert.equal(copyFor(hudCopy, "de")("experience", { percent: "12,50 %" }), "Erfahrung 12,50 %");
  assert.equal(copyFor(monsterRankCopy, "pt-BR")("party_giant"), "Gigante de grupo");
  assert.equal(copyFor(viewerCopy, "de")("teleportQueued", { name: "Jangan" }), "Teleport nach Jangan angefordert.");
  assert.equal(copyFor(viewerCopy, "tr")("walkQueued", { x: "1.234", y: "-567" }), "X 1.234 · Y -567 konumuna yürüme isteği gönderildi.");
  assert.equal(copyFor(viewerInventoryCopy, "pt-BR")("petTitle", { name: "Rooftrollen" }), "Rooftrollen · Bolsa do mascote");
});

test("schedule copy localizes recurrence and display times while keeping ISO days and the draft time", () => {
  for (const [key, entries] of Object.entries(scheduleCopy)) {
    assert.equal(entries.length, Object.keys(localeNames).length, key);
    for (const text of entries) {
      assert.ok(text.trim(), key);
      assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
    }
  }
  assert.equal(schedulePreset([6, 7]), "weekends");
  assert.equal(scheduleRecurrence([6, 7], "de"), "Wochenende");
  assert.equal(schedulePreset([1, 7]), "custom");
  assert.equal(weekdayName(1, "es", "long"), "lunes");
  assert.equal(weekdayName(7, "pt-BR", "long"), "domingo");
  assert.equal(scheduleClock("18:30", "de"), "18:30");
  assert.match(scheduleClock("18:30", "en"), /6:30\s*PM/);
  assert.equal(copyFor(scheduleCopy, "tr")("timezoneUnavailable"), "Saat dilimi kullanılamıyor");
  assert.equal(copyFor(scheduleCopy, "pt-BR")("repairTimezone"), "Edite este agendamento e escolha um fuso horário compatível.");
});

test("schedule occurrences use the server offset and label UTC if the zone is unavailable", () => {
  const first = Date.parse("2026-11-01T05:30:00Z") / 1000;
  const next = Date.parse("2026-11-08T06:30:00Z") / 1000;
  const format = {
    weekday: "short", hour: "2-digit", minute: "2-digit", month: "short", day: "numeric", timeZone: "UTC",
  } as const;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const utc = new Intl.DateTimeFormat(locale, format);
    assert.equal(scheduleOccurrence(first, "Legacy/Unavailable", locale, -14_400), utc.format(Date.UTC(2026, 10, 1, 1, 30)));
    assert.equal(scheduleOccurrence(next, "America/New_York", locale, -18_000), utc.format(Date.UTC(2026, 10, 8, 1, 30)));
    assert.equal(scheduleOccurrence(first, "Legacy/Unavailable", locale, 0), utc.format(first * 1000));
  }
  assert.equal(scheduleOccurrence(first, "America/New_York", "de"), scheduleOccurrence(first, "America/New_York", "de", -14_400));
  assert.match(scheduleOccurrence(first, "Legacy/Unavailable", "en", null), /05:30.*(?:UTC|GMT)/);
});

test("request error text resolves against the current language and preserves diagnostics", () => {
  for (const [source, entries] of Object.entries(requestErrorCopy)) {
    assert.equal(entries[0], source);
    assert.equal(entries.length, Object.keys(localeNames).length, source);
    assert.ok(entries.every((entry) => entry.trim()), source);
  }
  const error = new Error("Sign in to continue.");
  assert.deepEqual(requestErrorText(error, "tr"), { text: "Devam etmek için oturum aç.", locale: "tr" });
  assert.deepEqual(requestErrorText(error, "de"), { text: "Melde dich an, um fortzufahren.", locale: "de" });
  assert.equal(error.message, "Sign in to continue.");
  assert.deepEqual(requestErrorText(new Error("Request failed (503)."), "es"),
    { text: "La solicitud falló (503).", locale: "es" });
  assert.deepEqual(requestErrorText("Could not connect to Sroster.", "pt-BR"),
    { text: "Não foi possível conectar ao Sroster.", locale: "pt-BR" });
  const unknown = Object.assign(new Error("Unknown server diagnostic."), { status: 503 });
  assert.deepEqual(requestErrorText(unknown, "tr"), { text: "İstek başarısız oldu (503).", locale: "tr" });
  assert.equal(unknown.message, "Unknown server diagnostic.");
  assert.deepEqual(requestErrorText(new Error("Internal client diagnostic."), "de"),
    { text: "Anfrage fehlgeschlagen.", locale: "de" });
  assert.deepEqual(requestErrorText(new Error("Monster location unavailable."), "tr"),
    { text: "Canavar konumu kullanılamıyor.", locale: "tr" });
  const staleReplacement = "A newer report is required to activate the replacement credential.";
  const sessionChanged = "The browser session changed. Try again.";
  for (const locale of Object.keys(localeNames) as Locale[]) {
    assert.deepEqual(requestErrorText(staleReplacement, locale), {
      text: copyFor(requestErrorCopy, locale)(staleReplacement), locale,
    });
    assert.deepEqual(requestErrorText(Object.assign(new Error(sessionChanged), { status: 409 }), locale), {
      text: copyFor(requestErrorCopy, locale)(sessionChanged), locale,
    });
  }
  assert.deepEqual(requestErrorText(new Error("Select a character to browse its guild storage."), "es"),
    { text: "Selecciona un personaje para ver el almacén de su gremio.", locale: "es" });
});

test("every literal API error and publisher admission reason has dashboard translations", () => {
  function checkSources(directory: URL) {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      if (entry.isDirectory()) {
        checkSources(new URL(entry.name + "/", directory));
      } else if (entry.name.endsWith(".rs") && !/(^|_)tests\.rs$/.test(entry.name)) {
        const source = readFileSync(new URL(entry.name, directory), "utf8");
        const errors = source.matchAll(/\bApiError\(\s*(?:\w+::)*StatusCode::\w+\s*,\s*("(?:[^"\\]|\\.)*")/g);
        for (const [, literal] of errors) {
          assert.ok(Object.hasOwn(requestErrorCopy, JSON.parse(literal)), `${entry.name}: ${literal}`);
        }
      }
    }
  }
  const backend = new URL("../../backend/src/", import.meta.url);
  checkSources(backend);
  const admissions = readFileSync(new URL("admissions.rs", backend), "utf8");
  for (const [, literal] of admissions.matchAll(/Ok\(Some\(("(?:[^"\\]|\\.)*")\)\)/g)) {
    assert.ok(Object.hasOwn(requestErrorCopy, JSON.parse(literal)), literal);
  }
});

test("every checked-in phBot profile field, section, group, and fixed choice has five captions", () => {
  const catalog = new URL("../../backend/src/", import.meta.url);
  const filenames = readdirSync(catalog).filter((file) => file.endsWith("-fields.json"));
  const expected = new Set<string>();
  type Field = { section: string; group?: string; label: string; choices?: { label: string }[] };
  for (const filename of filenames) {
    const fields: Field[] = JSON.parse(readFileSync(new URL(filename, catalog), "utf8"));
    for (const field of fields) {
      for (const label of [field.section, field.group, field.label, ...(field.choices?.map((choice) => choice.label) ?? [])]) {
        if (label) expected.add(label);
      }
    }
  }
  assert.ok(expected.size > 0);
  assert.deepEqual(new Set(Object.keys(profileFieldCopy)), expected);
  for (const [source, captions] of Object.entries(profileFieldCopy)) {
    assert.equal(captions[0], source);
    assert.equal(captions.length, Object.keys(localeNames).length, source);
    assert.ok(captions.every((caption) => caption.trim()), source);
  }
  for (const [key, entries] of Object.entries(profileEditorCopy)) {
    assert.equal(entries.length, Object.keys(localeNames).length, key);
    for (const text of entries) {
      assert.ok(text.trim(), key);
      assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
    }
  }
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(profileEditorCopy, locale);
    const native = "İnci {names}";
    assert.ok(t("addSkill", { name: native, field: "A" }).includes(native));
    assert.ok(t("unavailableSkillAdditions", { names: native }).includes(native));
    assert.notEqual(t("choicesUnavailable"), t("noSkills"));
    assert.notEqual(t("choicesUnavailable"), t("skillGroupsUnavailable"));
  }
  assert.equal(profileFieldLabel("Store only items at or above an enhancement threshold", "tr"),
    "Yalnızca güçlendirmesi eşik ve üzerinde olan eşyaları depola");
  assert.equal(profileFieldLabel("Degree 12", "pt-BR"), "Grau 12");
  assert.equal(profileFieldLabel("Future schema caption", "de"), "Future schema caption");
});

test("roster, character navigation and appearance keep five translations and stable panel IDs", () => {
  for (const dictionary of [characterCopy, preferenceCopy, rosterCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  for (const { label, panels } of characterGroups) {
    assert.ok(characterCopy[label].every(Boolean));
    for (const panel of panels) {
      assert.equal(parseCharacterPanel(panel), panel);
      assert.deepEqual(characterCopy[panel], characterPanels[panel]);
    }
  }
  assert.equal(parseCharacterPanel("Envanter"), undefined);
  assert.equal(copyFor(characterCopy, "tr")("inventory"), "Envanter");
  assert.equal(copyFor(rosterCopy, "tr")("onlineCount", { online: "3", total: "6" }),
    "6 karakterden 3 tanesi çevrimiçi");
  assert.equal(copyFor(characterCopy, "de")("lastReport", { time: "2.12.2026, 14:03:12" }),
    "Aktualisiert 2.12.2026, 14:03:12");
});

test("navigation drafts retain their edits across locale, theme and unrelated navigation changes", () => {
  const original: Appearance = {
    revision: 1, character_page: "full", icon_style: "standard", locale: "en", theme: "system",
  };
  const draft: AppearanceDraft = { base: original, changes: { icon_style: "color_badge" } };
  const latest: Appearance = { ...original, revision: 4, character_page: "simple", locale: "de", theme: "dark" };
  assert.deepEqual(appearanceDraftUpdate(latest, draft), { revision: 4, icon_style: "color_badge" });
  assert.deepEqual(appearanceDraftUpdate({ ...latest, icon_style: "color_badge" }, draft),
    { revision: 4, icon_style: "color_badge" });
  assert.equal(appearanceDraftUpdate({ ...latest, icon_style: "soft_color" }, draft), null);
  assert.equal(appearanceDraftUpdate(latest, { ...draft, changes: { ...draft.changes, character_page: "full" } }), null);
  assert.deepEqual(draft.changes, { icon_style: "color_badge" });
});

test("navigation count labels identify online characters and unread reminders in every language", () => {
  const expected = {
    en: ["Roster: 0 of 6 online", "Reminders: 12,345 unread"],
    tr: ["Karakterler: 6 karakterden 0 tanesi çevrimiçi", "Hatırlatıcılar: 12.345 okunmamış"],
    de: ["Charaktere: 0 von 6 online", "Erinnerungen: 12.345 ungelesen"],
    es: ["Personajes: 0 de 6 en línea", "Recordatorios: 12.345 sin leer"],
    "pt-BR": ["Personagens: 0 de 6 online", "Lembretes não lidos: 12.345"],
  } satisfies Record<Locale, [string, string]>;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(shellCopy, locale);
    assert.deepEqual([
      t("rosterOnline", { online: (0).toLocaleString(locale), total: (6).toLocaleString(locale) }),
      t("remindersUnread", { count: (12345).toLocaleString(locale) }),
    ], expected[locale]);
  }
});


test("inventory and item search localize containers, results, accessibility and sort receipts", () => {
  for (const dictionary of [containerCopy, containerTabCopy, equipmentSlotCopy, inventorySortCopy, itemSearchCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.deepEqual(Object.keys(containerTabCopy), Object.keys(containerCopy));
  const results = copyFor(itemSearchCopy, "de");
  assert.equal(results("totals", {
    items: results("manyItems", { count: "1.028" }),
    places: results("singlePlace", { count: "1" }),
  }), "1.028 Gegenstände an 1 Fundstelle");
  assert.equal(results("results"), "Suchergebnisse für Gegenstände");
  assert.equal(new Set(Object.keys(localeNames).map((locale) => copyFor(itemSearchCopy, locale as Locale)("results"))).size, 5);
  assert.equal(copyFor(equipmentSlotCopy, "es")("emptySlot", { slot: "Espacio 0" }), "Espacio 0: vacío");
  assert.equal(copyFor(inventorySortCopy, "tr")("failed"), "phBot düzenlemeyi reddetti.");
});

test("filled inventory slots announce localized quantities and enhancement with the native name", () => {
  const name = "龍の弓 $& {slot}";
  const expected: Record<Locale, string> = {
    en: `Slot 13: ${name}. Enhancement +9. Quantity 12,345`,
    tr: `Yuva 13: ${name}. Güçlendirme +9. Miktar 12.345`,
    de: `Platz 13: ${name}. Verstärkung +9. Menge 12.345`,
    es: `Espacio 13: ${name}. Mejora +9. Cantidad 12.345`,
    "pt-BR": `Espaço 13: ${name}. Melhoria +9. Quantidade 12.345`,
  };
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const slot = copyFor(equipmentSlotCopy, locale)("slot", { number: "13" });
    assert.equal(equipmentSlotItemLabel(slot, { name, plus: 9, quantity: 12345 }, locale), expected[locale]);
  }
  assert.equal(equipmentSlotItemLabel("Waffe", { name }, "de"), `Waffe: ${name}`);
  assert.equal(equipmentSlotItemLabel("Waffe", { name, plus: 0, quantity: 0 }, "de"), `Waffe: ${name}. Menge 0`);
  assert.equal(equipmentSlotItemLabel("Waffe", { name, quantity: 1 }, "de"), `Waffe: ${name}. Menge 1`);
});

test("overlay settings and OBS output translate complete labels with matching placeholders", () => {
  for (const [key, entries] of Object.entries(overlayCopy)) {
    assert.equal(entries.length, Object.keys(localeNames).length, key);
    for (const text of entries) {
      assert.ok(text.trim(), key);
      assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
    }
  }
  const t = copyFor(overlayCopy, "pt-BR");
  assert.equal(t("characterAlias", { count: "2" }), "Personagem 2");
  assert.equal(t("gold", { count: "−1.000" }), "Ouro −1.000");
  assert.equal(copyFor(overlayCopy, "de")("sampleStrength"), "Stärke +3");
  for (const key of ["changedElsewhere", "reviewLatest", "discardDraft", "addressesInactive", "showAddresses", "hideAddresses"] as const) {
    const messages = (Object.keys(localeNames) as (keyof typeof localeNames)[])
      .map((locale) => copyFor(overlayCopy, locale)(key));
    assert.equal(new Set(messages).size, Object.keys(localeNames).length, key);
  }
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const name = "Işık {server}";
    const server = "Legion 2";
    const up = copyFor(overlayCopy, locale)("moveCharacterUp", { name, server });
    const down = copyFor(overlayCopy, locale)("moveCharacterDown", { name, server });
    assert.notEqual(up, down);
    assert.ok([up, down].every((label) => label.includes(name) && label.includes(server)));
  }
});

test("feedback forms and review keep stable category and relay IDs in every language", () => {
  for (const dictionary of [feedbackCopy, feedbackCategories, feedbackNoticeCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.deepEqual(Object.keys(feedbackCategories), ["incorrect", "missing", "idea", "problem", "translation", "other"]);
  assert.equal(copyFor(feedbackCategories, "de")("translation"), "Eine Übersetzung");
  assert.equal(copyFor(feedbackNoticeCopy, "es")("sending"), "Enviando aviso de Discord");
  assert.equal(copyFor(feedbackCopy, "pt-BR")("length", { count: "13", limit: "2.000", minimum: "10" }),
    "13 / 2.000 caracteres. Mínimo: 10.");
});

test("each account translation keeps the same placeholders and confirmation word", () => {
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const translate = copyFor(accountCopy, locale);
    for (const key of Object.keys(accountCopy) as (keyof typeof accountCopy)[]) {
      assert.ok(translate(key), `${key} in ${locale}`);
      assert.deepEqual(placeholders(translate(key)), placeholders(accountCopy[key][0]), `${key} in ${locale}`);
    }
    const instruction = translate("confirmDelete", { word: deletionWord });
    assert.match(instruction, /\bDELETE\b/);
    assert.deepEqual(placeholders(instruction), []);
  }
});

test("interpolating a character label preserves native names and supports translated word order", () => {
  const translate = copyFor(accountCopy, "tr");
  assert.equal(
    translate("openCharacter", { name: "Scout $& {server}", server: "Legion $1" }),
    "Legion $1 sunucusundaki Scout $& {server} karakterini aç",
  );
});

test("friend access review localizes scope and expiry while preserving reported and profile names", () => {
  for (const dictionary of [sharingCopy, durationCopy, permissionCopy, presetCopy, presetHelp]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  const t = copyFor(sharingCopy, "tr");
  assert.equal(t("shareWith", { name: "Rooftrollen $& {name}" }), "Rooftrollen $& {name} karakterini bir arkadaşınla paylaş");
  assert.equal(t("reviewAllAccounts", { recipient: "Player {recipient}" }),
    "Player {recipient}, mevcut ve gelecekteki tüm Silkroad hesaplarındaki karakterlere erişim kazanacak.");
  assert.deepEqual(grantDurations, ["keep", "", "3600", "86400", "604800", "2592000"]);
  assert.equal(copyFor(durationCopy, "pt-BR")("2592000"), "30 dias");
  assert.equal(grantAccessLabel("de", "read", grantPresets.training), "Nur Trainingsgebiet");
  assert.equal(grantAccessLabel("tr", "play"), "Tam oyun erişimi");
  assert.equal(grantAccessLabel("es", "read", ["social"]), "Personalizado");
  assert.equal(grantPermissionSummary("de", ["training_area", "run_bot"]), "Bot steuern und Trainingsgebiet");
  assert.deepEqual(grantPresets.settings, Object.keys(permissionCopy).filter((key) => key !== "use_items"));
});

test("public character copy describes just the public fields and preserves native values", () => {
  for (const dictionary of [publicLinkCopy, publicSectionCopy, publicSectionHelp, publicFactCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  const source = readFileSync(new URL("../../backend/src/sharing.rs", import.meta.url), "utf8");
  const ids = source.match(/const SECTIONS: [^=]+= \[([^\]]+)\]/)?.[1];
  assert.ok(ids);
  assert.deepEqual(Object.keys(publicSectionCopy), [...ids.matchAll(/"([a-z]+)"/g)].map((match) => match[1]));
  assert.deepEqual(Object.values(publicFacts).flat().sort(), Object.keys(publicFactCopy).sort());
  assert.ok(!isPublicSection("chat") && !isPublicSection("constructor"));
  assert.equal(copyFor(publicFactCopy, "en")("shield"), "Off hand");
  assert.equal(copyFor(characterCopy, "en")("shield"), "Off hand");
  assert.equal(copyFor(publicFactCopy, "en")("durability"), "Lowest durability");
  assert.equal(publicFactValue("weapon", "Native blade +7", "es"), "Native blade +7");
  assert.equal(publicFactValue("shield", null, "es"), "Espacio vacío");
  assert.equal(equipmentHandValue(null, "es"), "Espacio vacío");
  assert.equal(equipmentHandValue(undefined, "es"), "—");
  assert.equal(publicFactValue("weapon", undefined, "es"), null);
  assert.equal(publicFactValue("durability", 0, "es"), "0");
  assert.equal(publicFactValue("zone", "洞窟 $& {zone}", "tr"), "洞窟 $& {zone}");
  assert.equal(publicFactValue("x", 1234.25, "de"), "1.234,3");
  assert.equal(publicFactValue("xp_rate", 0, "es"), "0");
  assert.equal(publicFactValue("xp_rate", null, "es"), null);
  assert.equal(publicFactValue("online", false, "pt-BR"), "Off-line");
  assert.equal(publicFactValue("mobs", [], "de"), "Keine gemeldet");
  assert.equal(publicFactValue("mobs", null, "de"), "Monsterdaten nicht verfügbar");
  assert.equal(publicFactValue("mobs", ["Mangyang"], "de"), "Mangyang");
  assert.equal(publicFactValue("mobs", [{ name: "Mangyang" }], "de"), null);
});

test("shared gear uses translated layouts, slot details and distinct empty states", () => {
  const expected = {
    en: ["Inventory layout", "Grid", "List", "Slot 45"],
    tr: ["Envanter düzeni", "Izgara", "Liste", "Yuva 45"],
    de: ["Inventaransicht", "Raster", "Liste", "Platz 45"],
    es: ["Vista del inventario", "Cuadrícula", "Lista", "Espacio 45"],
    "pt-BR": ["Visualização do inventário", "Grade", "Lista", "Espaço 45"],
  } satisfies Record<Locale, string[]>;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const inventory = copyFor(inventoryCopy, locale);
    const slot = copyFor(equipmentSlotCopy, locale);
    const profile = copyFor(publicLinkCopy, locale);
    const slotLabel = slot("slot", { number: (45).toLocaleString(locale) });
    assert.deepEqual([inventory("inventoryLayout"), inventory("grid"), inventory("list"), slotLabel], expected[locale]);
    const name = "İpek Kılıcı {item}";
    const description = equipmentSlotItemLabel(slotLabel, { name, plus: 7, quantity: 12345 }, locale);
    assert.ok(description.startsWith(`${slotLabel}: ${name}`));
    assert.ok(description.includes((12345).toLocaleString(locale)));
    assert.notEqual(inventory("bagEmpty"), inventory("bagUnavailable"));
    assert.notEqual(profile("wornEmpty"), profile("emptySection"));
  }
});

test("installation phases and rotation deadlines follow the viewer's language", () => {
  for (const dictionary of [installationCopy, installationStatusCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  assert.equal(copyFor(installationStatusCopy, "de")("awaiting_report"), "Warte auf Verbindung");
  assert.equal(copyFor(installationStatusCopy, "tr")("reporting"), "Canlı");
  const t = copyFor(installationCopy, "es");
  assert.equal(t("created", { time: relativeAge(70, 100, "es") }), "Creada hace 30 segundos");
  assert.match(t("pending", { time: "14:05:09" }), /14:05:09/);
});

test("History, Statistics, Console, and Alerts copy keep their placeholders in every supported language", () => {
  for (const dictionary of [historyCopy, historyItemCopy, eventFilterCopy, eventKindCopy, eventDetailCopy,
    dailyCopy, goldHistoryCopy, guildStorageCopy, inventoryCopy, statisticsCopy, combatCopy,
    consoleCopy, consoleLogCategories, nativeLogCopy, commandActionCopy, commandStatusCopy,
    chatCopy, chatCategoryCopy, chatReceiptCopy, itemPictureCopy,
    alertCopy, alertGroupCopy, alertKindCopy, notesCopy, quietHoursCopy,
    deliveryCopy, deliveryStateCopy, discordCopy, pushCopy, expiryWarningCopy,
    goldComponentHelp, goldPreferencesCopy, marketCopy, mapCopy, mapEventCopy, routeCopy, routeStatusCopy]) {
    for (const [key, entries] of Object.entries(dictionary)) {
      assert.equal(entries.length, Object.keys(localeNames).length, key);
      for (const text of entries) {
        assert.ok(text.trim(), key);
        assert.deepEqual(placeholders(text), placeholders(entries[0]), key);
      }
    }
  }
  const t = copyFor(historyCopy, "tr");
  assert.equal(t("sinceNamedMark", { name: "Boss $& {name}" }), "Boss $& {name} işaretinden itibaren");
  assert.deepEqual(eventKinds.slice(0, 8), ["all", "drops", "gold", "storage_deposit", "storage_withdrawal",
    "guild_storage_deposit", "guild_storage_withdrawal", "levels"]);
  assert.equal(eventKindLabel("rare_drop", "de"), "Seltene Beute");
  assert.equal(eventKindLabel("future_native_kind", "pt-BR"), "future_native_kind");
});

test("the short stuck waits use the singular and plural forms in every language", () => {
  const expected = {
    en: ["1 minute", "5 minutes"],
    tr: ["1 dakika", "5 dakika"],
    de: ["1 Minute", "5 Minuten"],
    es: ["1 minuto", "5 minutos"],
    "pt-BR": ["1 minuto", "5 minutos"],
  } satisfies Record<Locale, [string, string]>;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(alertCopy, locale);
    assert.deepEqual([t("minute", { count: (1).toLocaleString(locale) }),
      t("minutes", { count: (5).toLocaleString(locale) })], expected[locale]);
  }
});

test("the Deaths journal uses localized counts, outcomes, search, and empty text", () => {
  const outcomes = { en: "Died", tr: "Öldü", de: "Gestorben", es: "Murió", "pt-BR": "Morreu" } satisfies Record<Locale, string>;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(historyCopy, locale);
    const count = (1532).toLocaleString(locale);
    assert.ok(t("deathCount", { count }).includes(count));
    assert.ok(t("deathCountOne", { count: (1).toLocaleString(locale) }).includes("1"));
    assert.notEqual(t("deaths"), t("events"));
    assert.equal(t("died"), outcomes[locale]);
    assert.equal(alertKindLabel("death", locale), outcomes[locale]);
    assert.notEqual(t("searchDeaths"), t("searchEvents"));
    assert.notEqual(t("noDeaths"), t("noEvents"));
  }
});

test("death recap ages, health and unavailable states use all five locales", () => {
  const expected = {
    en: "1.25 s before death", tr: "Ölümden 1,25 sn. önce", de: "1,25 s vor dem Tod",
    es: "1,25 s antes de morir", "pt-BR": "1,25 s antes da morte",
  } satisfies Record<Locale, string>;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(deathRecapCopy, locale);
    assert.equal(recapAge(1250, locale), expected[locale]);
    assert.equal(recapAge(0, locale), t("atDeath"));
    const number = (12_500).toLocaleString(locale);
    assert.ok(t("maximumHealth", { health: number }).includes(number));
    assert.ok(recapAge(17, locale).includes((0.017).toLocaleString(locale)));
    assert.notEqual(t("noBuffs"), t("buffsUnavailable"));
    assert.notEqual(t("noPotions"), t("potionsUnavailable"));
    assert.notEqual(t("hpPotion"), t("mpPotion"));
    assert.notEqual(t("vigorPotion"), t("hpPotion"));
    assert.deepEqual(recapMonsterLabels(0, locale), [t("normal")]);
    assert.deepEqual(recapMonsterLabels(1, locale), [t("champion")]);
    assert.deepEqual(recapMonsterLabels(16, locale), [t("normal"), t("partyMonster")]);
    assert.deepEqual(recapMonsterLabels(17, locale), [t("champion"), t("partyMonster")]);
    assert.deepEqual(recapMonsterLabels(20, locale), [t("giant"), t("partyMonster")]);
    assert.deepEqual(recapMonsterLabels(255, locale), []);
    assert.deepEqual(recapMonsterLabels(null, locale), []);
    assert.ok(t("recapFor", { name: "Rôôf {name}" }).includes("Rôôf {name}"));
  }
});

test("death recap hints require one fatal hit and matching native evidence", () => {
  const player = { fatal: true, attacker: { kind: "player", native_rank: null } } as const;
  const monster = { fatal: true, attacker: { kind: "monster", native_rank: 0 } } as const;
  assert.equal(recapThreatHint([player]), undefined);
  assert.equal(recapThreatHint([player], 0), undefined);
  assert.equal(recapThreatHint([player], 1), undefined);
  assert.equal(recapThreatHint([player, monster], 2), undefined);
  assert.equal(recapThreatHint([{ ...player, fatal: false }], 2), undefined);
  assert.equal(recapThreatHint([monster]), undefined);
  assert.equal(recapThreatHint([{ ...monster, attacker: { ...monster.attacker, native_rank: 99 } }]), undefined);
  const pk = recapThreatHint([player], 2);
  const party = recapThreatHint([{ ...monster, attacker: { ...monster.attacker, native_rank: 16 } }]);
  const elite = recapThreatHint([{ ...monster, attacker: { ...monster.attacker, native_rank: 7 } }]);
  assert.equal(pk, "murdererFatalHit");
  assert.equal(party, "strongMonsterFatalHit");
  assert.equal(elite, party);
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(deathRecapCopy, locale);
    assert.notEqual(t(pk!), t(party!));
  }
});

test("death alerts keep native killer names and format damage in all five locales", () => {
  const killer = "Kurt {damage}";
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const damage = (25000).toLocaleString(locale);
    const expected = {
      en: `The fatal hit from ${killer} dealt ${damage} damage.`,
      tr: `${killer} ölümcül darbede ${damage} hasar verdi.`,
      de: `Der tödliche Treffer von ${killer} verursachte ${damage} Schaden.`,
      es: `El golpe mortal de ${killer} infligió ${damage} de daño.`,
      "pt-BR": `O golpe fatal de ${killer} causou ${damage} de dano.`,
    } satisfies Record<Locale, string>;
    assert.equal(describeDeathAlert({ killer, damage: 25000 }, locale), expected[locale]);
  }
});

test("gold exchange receipts have separate localized outcomes for debits and credits", () => {
  const event = { kind: "exchange_gold", amount: 1200 } as HistoryEvent;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const result = describe(event, locale);
    const sent = describe({ ...event, amount: -1200 }, locale);
    assert.ok(result.includes((1200).toLocaleString(locale)));
    assert.ok(sent.includes((1200).toLocaleString(locale)));
    assert.notEqual(result, sent);
  }
});

test("note reminders display complete localized threshold messages", () => {
  const locales = Object.keys(localeNames) as Locale[];
  assert.deepEqual(locales.map((locale) => reminderDescription("level", 42, locale)), [
    "Reaches level 42", "42. seviyeye ulaşınca", "Erreicht Stufe 42", "Alcanza el nivel 42", "Alcança o nível 42",
  ]);
  assert.deepEqual(locales.map((locale) => reminderDescription("gold", 12_345, locale)), [
    "Gold above 12,345", "Altın 12.345 değerini aşınca", "Gold über 12.345", "Oro por encima de 12.345",
    "Ouro acima de 12.345",
  ]);
  for (const locale of locales) {
    const t = copyFor(notesCopy, locale);
    assert.equal(reminderDescription("gold", 0, locale), t("goldThreshold", { value: "0" }));
    assert.equal(reminderDescription("gold", null, locale), t("gold"));
    assert.equal(reminderDescription("game_disconnect", null, locale), t("game_disconnect"));
    assert.equal(reminderDescription("report_timeout", null, locale), t("report_timeout"));
  }
});

test("combat tables localize native encounter outcomes and preserve model identity", () => {
  const source = readFileSync(new URL("../../backend/src/combat.rs", import.meta.url), "utf8");
  const variants = source.match(/enum End \{([^}]+)\}/)?.[1].match(/\b[A-Z][a-zA-Z]+(?=,)/g) ?? [];
  assert.ok(variants.length > 0);
  const outcomes = variants.map((variant) => variant.replace(/[A-Z]/g,
    (letter, offset) => `${offset ? "_" : ""}${letter.toLowerCase()}`));
  const locales = Object.keys(localeNames) as Locale[];
  const nativeName = "Taoísta {model} $&";
  assert.deepEqual(locales.map((locale) => combatModelLabel(null, 12345, locale)), [
    "Monster model 12345", "Canavar modeli 12345", "Monstermodell 12345", "Modelo de monstruo 12345", "Modelo de monstro 12345",
  ]);
  for (const locale of locales) {
    const t = copyFor(combatCopy, locale);
    assert.equal(combatModelLabel(nativeName, 12345, locale), nativeName);
    assert.equal(new Set([t("archiveOnly"), t("awaiting"), t("disabled")]).size, 3);
    assert.notEqual(t("monsterTotals"), t("encounterViews"));
    assert.notEqual(t("noMonsterTotals"), t("noCompletedEncounters"));
    assert.equal(new Set([t("highestHit"), t("criticalHits"), t("blockedAttacks"), t("hits"), t("directDamage")]).size, 5);
    assert.equal(new Set([t("averageDirectDps"), t("recentDirectDps"), t("measuringDirectDps"), t("directDamage")]).size, 4);
    assert.equal(combatTargetHealth(null, 2_000, locale), t("targetHpUnavailable"));
    assert.equal(combatTargetHealth(0, null, locale), t("targetHpOnly", { current: (0).toLocaleString(locale) }));
    assert.equal(combatTargetHealth(1_200, 2_000, locale), t("targetHp", {
      current: (1_200).toLocaleString(locale), max: (2_000).toLocaleString(locale),
    }));
    for (const outcome of outcomes) {
      assert.ok(Object.hasOwn(combatCopy, outcome), outcome);
      assert.notEqual(t(outcome as keyof typeof combatCopy), t("observed"));
    }
  }
});

test("route text localizes calculation and library feedback while preserving server names and zeroes", () => {
  const route = copyFor(routeCopy, "tr");
  assert.equal(route("serverScripts", { server: "Legion $& {server}" }),
    "Legion $& {server} sunucusundaki betiklerin");
  assert.equal(route("waiting", { number: "0" }), "0 sn. bekleme");
  assert.equal(route("waypointAxis", { point: mapWaypointLabel("stop-id", 1, "tr"), axis: "X" }), "Ara durak 1 · X");
  assert.equal(route("waypointsFor", { name: "Scout $& {name}" }), "Scout $& {name} için rota noktaları");
  assert.equal(copyFor(routeCopy, "de")("gold", { amount: "0" }), "0 Gold");
  assert.notEqual(copyFor(routeCopy, "de")("unknown"), "0 Gold");
  assert.equal(route("portalArrival", { area: "Mağara 32769", point: "X 0 · Y 2 · Z 0" }),
    "Varış · Mağara 32769 · X 0 · Y 2 · Z 0");
  assert.equal(copyFor(routeStatusCopy, "pt-BR")("running"), "O phBot está calculando a rota.");
});

test("route duration localizes complete units at the second, minute and hour boundaries", () => {
  assert.equal(formatRouteDuration(0, "tr"), "0 sn.");
  assert.equal(formatRouteDuration(59.4, "es"), "59 s");
  assert.equal(formatRouteDuration(59.6, "de"), "1 Min. 00 Sek.");
  assert.equal(formatRouteDuration(65, "en"), "1m 05s");
  assert.equal(formatRouteDuration(3660, "pt-BR"), "1 h 01 min");
  assert.equal(formatRouteDuration(3600000, "de"), "1.000 Std. 00 Min.");
});

test("route fare counts and contextual portal labels use the selected language", () => {
  const locales = Object.keys(localeNames) as Locale[];
  const name = "Donwhang $& {point}";
  assert.deepEqual(locales.map((locale) => formatRouteFareCount(12345, locale)), [
    "Teleport fares (12,345)", "Işınlanma ücretleri (12.345)", "Teleportkosten (12.345)",
    "Costes de teletransporte (12.345)", "Custos de teleporte (12.345)",
  ]);
  assert.equal(formatRouteFareCount(0, "tr"), "Işınlanma ücretleri (0)");
  assert.deepEqual(locales.map((locale) => {
    const point = mapPointFormatter(locale, true)({ x: 1.5, y: 0, z: -2.25 });
    return copyFor(routeCopy, locale)("viewPortalArrivalAt", { area: name, point });
  }), [
    `View arrival on map · ${name} · X 1.5 · Y 0 · Z -2.25`,
    `Varışı haritada göster · ${name} · X 1,5 · Y 0 · Z -2,25`,
    `Ankunft auf der Karte anzeigen · ${name} · X 1,5 · Y 0 · Z -2,25`,
    `Ver llegada en el mapa · ${name} · X 1,5 · Y 0 · Z -2,25`,
    `Ver chegada no mapa · ${name} · X 1,5 · Y 0 · Z -2,25`,
  ]);
  assert.equal(copyFor(mapCopy, "de")("walkOnPortalAt", { name, point: "X 0 · Y 0 · Z 0" }),
    `Portal zum Durchlaufen · ${name} · X 0 · Y 0 · Z 0`);
});

test("map labels preserve native names and region IDs while formatting human-readable coordinates", () => {
  const map = copyFor(mapCopy, "tr");
  assert.equal(map("mapLabel", { region: "32769", name: "Scout $& {region}" }),
    "32769 bölgesindeki konumlar, odak Scout $& {region}");
  assert.equal(map("region", { id: "32769" }), "Bölge 32769");
  assert.equal(mapPointFormatter("de")({ x: 0, y: -1234.25 }), "X 0 · Y -1.234,3");
  assert.equal(mapPointFormatter("en")({ x: 0, y: -1234.25 }), "X 0 · Y -1,234.3");
  assert.equal(mapWaypointLabel("destination", 2, "es"), "Destino");
  assert.equal(mapWaypointLabel("stop-id", 3, "tr"), "Ara durak 3");
  assert.equal(copyFor(mapEventCopy, "tr")("hours", { number: "6" }), "6 sa.");
});

test("map radar and actor tooltips use complete messages for the active language", () => {
  const locales = Object.keys(localeNames) as Locale[];
  assert.deepEqual(locales.map((locale) => copyFor(mapRadarCopy, locale)("recent", { count: (12345).toLocaleString(locale) })), [
    "Reporting characters (12,345)", "Rapor gönderen karakterler (12.345)", "Meldende Figuren (12.345)",
    "Personajes que informan (12.345)", "Personagens que enviam dados (12.345)",
  ]);
  const name = "Native $& {point}";
  for (const locale of locales) {
    const t = copyFor(mapCopy, locale);
    const point = mapPointFormatter(locale)({ x: 1234.75, y: -100 });
    const layer = t("drops");
    const values = { layer, name, point };
    assert.equal(mapActorPositionLabel(locale, values), `${layer} · ${name} · ${point}`);
    assert.equal(mapActorPositionLabel(locale, values, 0), `${layer} · ${name} · ${point}`);
    assert.equal(mapActorPositionLabel(locale, values, 12), `${layer} · ${name} +12 · ${point}`);
    assert.ok(copyFor(mapRadarCopy, locale)("limited").length > 0);
  }
});

test("the journal exposes the audited categories in order and preserves exact event IDs", () => {
  assert.deepEqual(Object.entries(eventFilterCopy).map(([id, labels]) => [id, labels[0]]), [
    ["all", "Everything"], ["deaths", "Deaths"], ["levels", "Level ups"], ["attack", "Attacks"],
    ["gm", "GMs"], ["unique", "Uniques"], ["drops", "Drops"], ["messages", "Messages"],
    ["connection", "Bot and connection"], ["alchemy", "Alchemy"],
  ]);
  assert.ok(eventKinds.includes("death") && eventKinds.includes("transport_death"));
  assert.ok(eventKinds.includes("alchemy_attempt") && eventKinds.includes("gold"));
  for (const acquisition of ["item_trade", "item_pickup", "item_purchase"] as const) {
    assert.ok(eventKinds.includes(acquisition));
    assert.ok(!Object.hasOwn(eventFilterCopy, acquisition));
  }
});

test("consignment sale details keep exact native labels and full-range prices", () => {
  const name = "İşaretli eşya {gold}";
  const amount = "18446744073709551615";
  const entry = { kind: "consignment_sale", consignment_sale: {
    model: 731, name, quantity: 3000, listed_price: amount,
  } } as HistoryEvent;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const item = `${name} × ${(3000).toLocaleString(locale)}`;
    const gold = BigInt(amount).toLocaleString(locale);
    const expected = {
      en: `${item} listed for ${gold} gold`,
      tr: `${item}, ${gold} altına listelendi`,
      de: `${item} für ${gold} Gold eingestellt`,
      es: `El precio anunciado de ${item} es de ${gold} de oro`,
      "pt-BR": `O preço anunciado de ${item} é de ${gold} de ouro`,
    } satisfies Record<Locale, string>;
    assert.equal(describe(entry, locale), expected[locale]);
    const unavailable = { ...entry, consignment_sale: { model: 731, name: null, quantity: null, listed_price: null } };
    assert.equal(describe(unavailable, locale), copyFor(eventDetailCopy, locale)("model", { number: "731" }));
  }
  const zero = { ...entry, consignment_sale: { model: 731, name, quantity: null, listed_price: "0" } };
  assert.equal(describe(zero, "en"), `${name} listed for 0 gold`);
});

test("Alert labels cover the API rule IDs, quiet-hour exceptions and standalone receipts", () => {
  const alerts = readFileSync(new URL("../../backend/src/alerts.rs", import.meta.url), "utf8");
  const quiet = readFileSync(new URL("../../backend/src/alerts/quiet.rs", import.meta.url), "utf8");
  const ruleIds = alerts.match(/const KINDS: [^=]+= &\[([^\]]+)\]/)?.[1];
  const exceptions = quiet.match(/const EXCEPTIONS: [^=]+= &\[([^\]]+)\]/)?.[1];
  assert.ok(ruleIds && exceptions);
  const ids = `${ruleIds},${exceptions},"item_watch","test"`.matchAll(/"([a-z_]+)"/g);
  assert.deepEqual(Object.keys(alertKindCopy).sort(), [...new Set([...ids].map(([, id]) => id))].sort());
});

test("Alert formatting preserves native zone text, numeric region IDs, and zero", () => {
  const position = { region: 32769, x: 0, y: 1234.25 };
  assert.equal(alertLocation({ ...position, zone: "洞窟 $& {id}" }, "de"), "洞窟 $& {id} · X 0 · Y 1.234,3");
  assert.equal(alertLocation(position, "tr"), "Bölge 32769 · X 0 · Y 1.234,3");
  assert.equal(alertTitle("level_up", 0, "de"), "Stufenaufstieg · 0");
  assert.equal(alertTitle("level_up", null, "de"), "Stufenaufstieg");
  assert.equal(alertTitle("no_progress", 15, "pt-BR"), "Sem progresso há pelo menos 15 min");
  assert.equal(alertTitle("login_queue", 60, "pt-BR"), "Fila de login concluída · Esperou 60 segundos");
  assert.equal(alertKindLabel("future_kind", "es"), "Alerta del juego");
  assert.equal(alertKindLabel("toString", "de"), "Spielwarnung");
  assert.equal(alertAge(1000, 1120, "de"), "vor 2 Minuten");
  assert.equal(alertAge(1200, 1100, "de"), "jetzt");
});

test("The alert bell caps the visible badge and exposes the full count in every language", () => {
  for (const locale of Object.keys(localeNames) as Locale[]) {
    assert.equal(alertUnreadBadge(undefined, locale), null);
    assert.equal(alertUnreadBadge(0, locale), null);
    assert.equal(alertUnreadBadge(99, locale), (99).toLocaleString(locale));
    assert.equal(alertUnreadBadge(1234, locale), `${(99).toLocaleString(locale)}+`);
    const count = (1234).toLocaleString(locale);
    const name = copyFor(shellCopy, locale)("unreadNotifications", { count });
    assert.ok(name.includes(count));
    assert.ok(!name.includes("{count}"));
    assert.equal(requestErrorText("Alert unavailable.", locale).text, copyFor(requestErrorCopy, locale)("Alert unavailable."));
  }
});

test("grouped disconnects retain the exact visible characters in all five languages", () => {
  const server = "Legion {server} $&";
  const first = { character: 17, name: "Taoísta {name}", server };
  const second = { ...first, character: 26, name: "Bıçak $&" };
  assert.equal(disconnectAlertContent([first], "en"), null);
  assert.equal(disconnectAlertContent(null, "tr"), null);
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const names = new Intl.ListFormat(locale);
    const same = disconnectAlertContent([first, second], locale)!;
    assert.ok(same.title.includes(server));
    assert.equal(same.parts.map((part) => part.text).join(""), names.format([first.name, second.name]));
    assert.deepEqual(same.parts.flatMap((part) => part.character ?? []), [17, 26]);
    const mixed = disconnectAlertContent([first, { ...second, server: "Other server" }], locale)!;
    assert.equal(mixed.title, copyFor(alertCopy, locale)("disconnectGroup"));
    assert.equal(mixed.parts.map((part) => part.text).join(""),
      names.format([`${first.name} (${server})`, `${second.name} (Other server)`]));
  }
});

test("Delivery receipts cover both queues and distinguish push provider acceptance", () => {
  const schema = readFileSync(new URL("../../backend/src/schema.sql", import.meta.url), "utf8");
  for (const channel of ["push", "discord"] as const) {
    const table = schema.split(`CREATE TABLE IF NOT EXISTS ${channel}_alert_deliveries (`)[1];
    const states = table?.match(/CHECK\(state IN \(([^)]+)\)\)/)?.[1];
    assert.ok(states, channel);
    const ids = [...states.matchAll(/'([a-z_]+)'/g)].map(([, id]) => id);
    assert.deepEqual(Object.keys(deliveryStateCopy).sort(), ids.sort(), channel);
    for (const locale of Object.keys(localeNames) as Locale[]) {
      assert.notEqual(deliveryStateLabel("sent", channel, locale), deliveryStateLabel("unconfirmed", channel, locale));
    }
  }
  assert.equal(deliveryStateLabel("sent", "push", "de"), "Vom Push-Dienst angenommen");
  assert.equal(deliveryStateLabel("sent", "discord", "de"), "Gesendet");
  assert.equal(deliveryStateLabel("muted", "discord", "pt-BR"), "Silenciado durante o horário de silêncio");
  assert.equal(deliveryStateLabel("toString", "push", "es"), "Estado de entrega no disponible");
});

test("History descriptions localize measured values and preserve names, model IDs and zero", () => {
  const event: HistoryEvent = {
    id: 1, at: 123, kind: "gold", label: null, amount: 12345, previous: 0,
    elapsed_seconds: null, character_id: 2, character: "Scout", server: "Legion",
  };
  assert.equal(describe(event, "de"), "0 → 12.345 Gold");
  assert.equal(describe({ ...event, kind: "storage_deposit" }, "es"), "Se depositaron 12.345 de oro");
  assert.equal(describe({ ...event, kind: "drop", amount: 12345 }, "de"), "Modell 12345");
  assert.equal(describe({ ...event, kind: "login_queue", amount: 1234 }, "de"), "1.234 Sekunden gewartet");
  assert.equal(describe({ ...event, kind: "alchemy_attempt", label: "芙蓉 $&", amount: 0,
    alchemy_attempt: { slot: 14, success: false, model: 12345 } }, "de"), "芙蓉 $& · Fehlgeschlagen · +0");
  assert.equal(describe({ ...event, kind: "job_level_up", previous: 4, amount: 5,
    elapsed_seconds: 3660 }, "tr"), "Meslek seviyesi 4 → 5 · 1 sa. 1 dk.");
  assert.equal(levelDuration(3660), "1h 1m");
  assert.equal(levelDuration(0, "de"), "0 Sek.");
  assert.equal(levelDuration(null, "de"), null);
});

test("Summary links use real calendar days across month, year, and local clock changes", () => {
  assert.equal(localDay(new Date(2026, 11, 1, 0, 15)), "2026-12-01");
  assert.equal(historyDayParam("2024-02-29"), "2024-02-29");
  for (const invalid of ["2026-02-29", "2026-2-09", "2026-04-31", "0000-01-01", "31/03/2024", 20260331, null]) {
    assert.equal(historyDayParam(invalid), undefined);
  }
  assert.equal(offsetHistoryDay("2024-03-01", -1), "2024-02-29");
  assert.equal(offsetHistoryDay("2024-03-31", 1), "2024-04-01");
  assert.equal(offsetHistoryDay("2026-12-31", 1), "2027-01-01");
  assert.equal(formatHistoryDay("2024-03-31", "de"), "31.03.2024");
  assert.equal(formatHistoryDay("2024-03-31", "en"), "Mar 31, 2024");
});

test("History localizes coverage without rewriting the observer or counted amounts", () => {
  const guild = copyFor(guildStorageCopy, "de");
  assert.equal(guild("firstSeen", { character: "Légion {time} $&", time: "31.03.2024" }),
    "Légion {time} $& hat diesen Inhalt erstmals am 31.03.2024 beobachtet.");
  assert.equal(guild("occupied", { used: "0", capacity: "128" }), "Belegte Plätze 0/128");
  const day = copyFor(dailyCopy, "pt-BR");
  assert.equal(day("oneReport", { count: "1", time: "14:00" }), "1 relatório às 14:00");
  assert.equal(day("multipleReports", { count: "2", first: "14:00", last: "14:30" }), "2 relatórios · 14:00 – 14:30");
  const midnightLabels = (Object.keys(localeNames) as Locale[]).map((locale) => {
    const summary = copyFor(dailyCopy, locale);
    assert.notEqual(summary("botTimeAfterMidnight"), summary("eventsOnly"));
    return summary("botTimeAfterMidnight");
  });
  assert.equal(new Set(midnightLabels).size, 5);
});

test("Gold preferences preserve native names in the character picker label", () => {
  const t = copyFor(goldPreferencesCopy, "de");
  assert.equal(t("none"), "Kein Charakter");
  assert.equal(t("selected", { count: "2" }), "2 Charaktere");
  assert.equal(t("chooseExclusions", { selection: "Bard $& {selection} · Legion" }),
    "Wähle auszuschließende Charaktere. Aktuelle Auswahl ist Bard $& {selection} · Legion.");
});

test("Notes checklist progress and task state preserve the author's text in all five languages", () => {
  const task = "Işık $& {task}";
  const expected: Record<Locale, [string, string, string]> = {
    en: ["0 of 1 complete", `Task “${task}” is complete.`, `Task “${task}” is open.`],
    tr: ["1 görevden 0 tanesi tamamlandı", `“${task}” görevi tamamlandı.`, `“${task}” görevi açık.`],
    de: ["0 von 1 erledigt", `Die Aufgabe „${task}“ ist erledigt.`, `Die Aufgabe „${task}“ ist offen.`],
    es: ["0 de 1 completadas", `La tarea «${task}» está completada.`, `La tarea «${task}» está pendiente.`],
    "pt-BR": ["0 de 1 concluídas", `A tarefa “${task}” foi concluída.`, `A tarefa “${task}” está pendente.`],
  };
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(notesCopy, locale);
    assert.deepEqual([
      t("checklistProgress", { completed: (0).toLocaleString(locale), total: (1).toLocaleString(locale) }),
      t("completedTaskText", { task }),
      t("openTaskText", { task }),
    ], expected[locale]);
  }
});

test("Market distinguishes an empty server, excluded matches and an emptied page", () => {
  assert.equal(marketEmptyState(0, 0, 0, true), "server");
  assert.equal(marketEmptyState(12, 0, 0, true), "filter");
  assert.equal(marketEmptyState(12, 0, 50, true), "filter");
  assert.equal(marketEmptyState(12, 2, 50, true), "page");
  assert.equal(marketEmptyState(undefined, undefined, 0, false), "server");
  assert.equal(marketEmptyState(undefined, undefined, 0, true), "filter");
  const t = copyFor(marketCopy, "tr");
  assert.equal(t("noServerListings", { server: "Realm $& {server}" }),
    "Realm $& {server} sunucusunda açık tezgâh ilanı yok.");
});

test("Market results announce the selected native server in the viewer's language", () => {
  const server = "IŞIK $& {server}";
  const labels: Record<Locale, string> = {
    en: `Market listings on ${server}`,
    tr: `${server} sunucusundaki pazar ilanları`,
    de: `Marktangebote auf ${server}`,
    es: `Ofertas del mercado en ${server}`,
    "pt-BR": `Anúncios do mercado em ${server}`,
  };
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(marketCopy, locale);
    assert.equal(t("serverListings", { server }), labels[locale]);
    assert.ok(t("listings").trim());
  }
});

test("Statistics format preserves the API percentage unit, observed zero, and missing values", () => {
  const english = formatStatistics("en");
  assert.equal(english.percent(0), "0%");
  assert.equal(english.percent(1.25), "1.25%");
  assert.equal(english.percent(102.5), "102.5%");
  const german = formatStatistics("de", 1);
  assert.equal(german.number(1234.56), "1.234,6");
  assert.equal(german.number(0), "0");
  assert.match(german.percent(1.25), /^1,25\s+%$/u);
  assert.equal(german.number(null), "—");
  assert.equal(german.percent(undefined), "—");
  assert.equal(german.number("10"), "—");
});

test("The hourly experience display distinguishes repeated local times on the same day", () => {
  const first = Date.parse("2026-10-25T00:00:00Z") / 1000;
  const second = Date.parse("2026-10-25T01:00:00Z") / 1000;
  assert.match(formatStatisticsHour(first, "en", "Europe/Berlin"), /2:00.*GMT\+2$/);
  assert.match(formatStatisticsHour(second, "en", "Europe/Berlin"), /2:00.*GMT\+1$/);
});

test("Console copy covers the command and receipt IDs used by the server", () => {
  const schema = readFileSync(new URL("../../backend/src/schema.sql", import.meta.url), "utf8");
  const table = schema.split("CREATE TABLE IF NOT EXISTS gameplay_commands (")[1]?.split("\n);")[0];
  assert.ok(table);
  const actions = table.match(/action IN \(([^)]+)\)/)?.[1];
  const storedStatuses = table.match(/status IN \(([^)]+)\)/)?.[1];
  assert.ok(actions && storedStatuses);
  const ids = (list: string) => [...list.matchAll(/'([^']+)'/g)].map((match) => match[1]);
  assert.deepEqual(Object.keys(commandActionCopy).sort(), ids(actions).sort());

  const commands = readFileSync(new URL("../../backend/src/commands.rs", import.meta.url), "utf8");
  const statusCase = commands.split("pub(crate) fn receipt_status_sql()")[1]?.split("\n}")[0];
  assert.ok(statusCase);
  const calculatedStatuses = [...statusCase.matchAll(/THEN '([^']+)'/g)].map((match) => match[1]);
  assert.deepEqual(Object.keys(commandStatusCopy).sort(),
    [...ids(storedStatuses), ...calculatedStatuses, "requestedInPhBot", "arrivalObserved"].sort());
});

test("Console formatting preserves native names, numeric zero, and publisher receipt meaning", () => {
  const log: Extract<ConsoleEntry, { source: "log" }> = {
    id: -5, at: 123, character: "Scout", source: "log", category: "experience", kind: "experience_gain",
    label: null, amount: 12345, sp: 0, x: null, y: null,
  };
  assert.equal(consoleMessage(log, "de"), "12.345 EXP und 0 SP erhalten");
  assert.equal(consoleMessage({ ...log, category: "walking", kind: "script_teleport" }, "pt-BR"),
    "O script está tentando um teletransporte.");
  assert.equal(consoleMessage({ ...log, category: "skills", kind: "mastery_level_up", label: "冷気 $& {level}", amount: 120 }, "de"),
    "冷気 $& {level} hat Stufe 120 erreicht");
  assert.equal(consoleMessage({ ...log, category: "plugins", kind: "plugin_loaded", label: "Embedded Agent",
    version: "1.2.003", python_version: "3.8.10" }, "pt-BR"), "Embedded Agent v1.2.003 carregado (Python 3.8.10)");
  assert.equal(consoleMessage({ ...log, category: "other", kind: "repair_item", label: "龍の弓" }, "en"),
    "Repairing 龍の弓");
  assert.equal(consoleMessage({ ...log, category: "other", kind: "store_item" }, "de"),
    "Ein Gegenstand wird eingelagert");
  assert.equal(consoleMessage({ ...log, kind: "unknown_type", category: "plugins" }, "tr"), "Eklentiler");
  const command: Extract<ConsoleEntry, { source: "command" }> = {
    id: 5, at: 123, character: "Scout", source: "command", kind: "reverse_return", status: "done",
  };
  assert.equal(consoleMessage(command, "en"), "Reverse return · Requested in phBot");
  assert.equal(consoleMessage({ ...command, arrival_observed: true }, "en"), "Reverse return · Arrival observed");
  assert.equal(consoleMessage({ ...command, kind: "return_to_town" }, "en"), "Return to town · Requested in phBot");
  assert.equal(consoleMessage({ ...command, kind: "return_to_town", arrival_observed: true }, "en"),
    "Return to town · Arrival observed");
  assert.equal(consoleMessage({ ...command, arrival_observed: true }, "tr"), "Ters dönüş · Varış gözlemlendi");
  assert.equal(consoleMessage({ ...command, kind: "sort_inventory" }, "en"), "Sort carried inventory · Confirmed by publisher");
  assert.equal(consoleMessage({ ...command, kind: "set_bot_notifications", status: "unconfirmed" }, "de"),
    "Bot-Benachrichtigungen speichern · Unbestätigt");
  assert.equal(consoleMessage({ ...command, kind: "future_action", status: "future_state" }, "pt-BR"), "future_action · future_state");
});

test("Chat translations preserve protocol choices and publisher acknowledgement meaning", () => {
  assert.deepEqual(Object.keys(chatCategoryCopy), allChatCategories);
  for (const channel of chatSendChannels) {
    assert.ok(Object.hasOwn(chatCategoryCopy, channel === "all" ? "general" : channel));
  }
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const category = copyFor(chatCategoryCopy, locale);
    assert.notEqual(category("party_union"), category("union"));
  }
  const de = copyFor(chatCopy, "de");
  assert.equal(de("seenBy", { name: "송 $& {count}" }), "Von 송 $& {count} gesehen");
  assert.equal(de("oneInvalid", { count: "1" }), "1 Nachricht konnte nicht authentifiziert werden.");
  assert.equal(de("manyInvalid", { count: "3" }), "3 Nachrichten konnten nicht authentifiziert werden.");
  assert.equal(copyFor(chatReceiptCopy, "pt-BR")("sent"), "Aceito pelo phBot");
  assert.equal(copyFor(chatReceiptCopy, "en")("unconfirmed"), "Send unconfirmed");
});

test("the Chat send summary renders the publisher receipt in the selected language", () => {
  const summaries = {
    en: "Recent sends · Accepted by phBot",
    tr: "Son gönderimler · phBot kabul etti",
    de: "Letzte Sendeversuche · Von phBot angenommen",
    es: "Envíos recientes · Aceptado por phBot",
    "pt-BR": "Envios recentes · Aceito pelo phBot",
  } satisfies Record<Locale, string>;
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const status = copyFor(chatReceiptCopy, locale)("sent");
    assert.equal(copyFor(chatCopy, locale)("recentSends", { status }), summaries[locale]);
  }
});

test("Item-picture captions translate only the fallback name and preserve private name choices", () => {
  assert.equal(pictureItemName({ name: "Unknown item", name_known: false }, "tr"), "Bilinmeyen eşya");
  assert.equal(pictureItemName({ name: "Unknown item" }, "tr"), "Unknown item");
  assert.equal(pictureItemName({ name: "Jade & 冷気" }, "de"), "Jade & 冷気");
  const t = copyFor(itemPictureCopy, "tr");
  assert.equal(t("previewAlt", { item: "Jade $& {character}" }), "Jade $& {character} eşyasının görseli");
  assert.equal(t("namedPreviewAlt", { item: "Jade", character: "Scout" }), "Scout karakterinin Jade eşyasının görseli");
});
