import test from "node:test";
import assert from "node:assert/strict";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { admissionListKey, admissionReviewCountKey, invalidateAdmissions } from "../src/lib/admission-queries.ts";
import { apiResponse, ApiError, readableQueryData, sessionSocketUrl } from "../src/lib/api.ts";
import { dashboardQueryCache } from "../src/lib/query-cache.ts";
import { batchViewRequests, LiveViews } from "../src/lib/live-views.ts";
import { noteDetailKey, notePageKey, notesKey } from "../src/lib/note-queries.ts";

test("private dashboard recovery sockets keep their expected session and telemetry filters", () => {
  const dashboard = sessionSocketUrl("/api/live", "https://sroster.example/notes", "active-scope");
  assert.equal(dashboard.href, "wss://sroster.example/api/live?cache_scope=active-scope");
  const focused = sessionSocketUrl("/api/telemetry/live?focus=7", "http://localhost:5173/map", "next-scope");
  assert.equal(focused.href, "ws://localhost:5173/api/telemetry/live?focus=7&cache_scope=next-scope");
  const filtered = sessionSocketUrl("/api/items/live?q=%C4%B0ksir&offset=50", "https://sroster.example/items", "active-scope");
  assert.equal(filtered.href, "wss://sroster.example/api/items/live?q=%C4%B0ksir&offset=50&cache_scope=active-scope");
  const market = sessionSocketUrl("/api/public/market/live?offset=50", "https://sroster.example/market", null);
  assert.equal(market.href, "wss://sroster.example/api/public/market/live?offset=50");
  const gallery = sessionSocketUrl("/api/layout-gallery/live?surface=roster", "https://sroster.example/layouts", "guest");
  assert.equal(gallery.href, "wss://sroster.example/api/layout-gallery/live?surface=roster&cache_scope=guest");
});

test("scoped account downloads preserve the response bytes and surface a replaced session", async (t) => {
  const path = "/api/account/export";
  const archive = '{"integer":9223372036854775807,"message":"Kılıç"}\n';
  const signal = new AbortController().signal;
  const fetch = t.mock.method(globalThis, "fetch", async (requested: string, options: RequestInit) => {
    assert.equal(requested, path);
    assert.equal(options.signal, signal);
    assert.equal(options.cache, "no-store");
    assert.equal(options.credentials, "same-origin");
    const expectedSession = new Headers(options.headers).get("X-Sroster-Cache-Scope");
    if (expectedSession === "active-session") {
      return new Response(archive, { headers: { "Content-Type": "application/json" } });
    }
    assert.equal(expectedSession, "previous-session");
    return Response.json({ error: "The browser session changed. Try again." }, { status: 409 });
  });
  const response = await apiResponse(path, { cacheScope: "active-session", signal });
  assert.equal(await (await response.blob()).text(), archive);
  await assert.rejects(apiResponse(path, { cacheScope: "previous-session", signal }),
    (error) => error instanceof ApiError && error.status === 409 && error.message === "The browser session changed. Try again.");
  assert.equal(fetch.mock.callCount(), 2);
});

test("admission frames and mutation refreshes stay in their signed-in session cache", async () => {
  const client = new QueryClient();
  const list = { topic: "admissions" } as const;
  const count = { topic: "admission_review_count" } as const;
  function sessionViews(scope: string) {
    const views = new LiveViews();
    views.add(list, (data) => client.setQueryData(admissionListKey(scope), data));
    views.add(count, (data) => client.setQueryData(admissionReviewCountKey(scope), data));
    return views;
  }

  const previous = sessionViews("first-session");
  previous.receive(list, { characters: [{ name: "First owner candidate" }] });
  previous.receive(count, { pending: 1 });
  const current = sessionViews("second-session");
  assert.equal(client.getQueryData(admissionListKey("second-session")), undefined);
  assert.equal(client.getQueryData(admissionReviewCountKey("second-session")), undefined);
  assert.equal(client.getQueryData(admissionListKey(null)), undefined);
  assert.equal(client.getQueryData(admissionReviewCountKey(null)), undefined);

  current.receive(list, { characters: [] });
  current.receive(count, { pending: 0 });
  previous.receive(count, { pending: 2 });
  await invalidateAdmissions(client, "first-session");
  assert.deepEqual(client.getQueryData(admissionListKey("second-session")), { characters: [] });
  assert.deepEqual(client.getQueryData(admissionReviewCountKey("second-session")), { pending: 0 });
  for (const key of [admissionListKey, admissionReviewCountKey]) {
    assert.equal(client.getQueryState(key("first-session"))?.isInvalidated, true);
    assert.equal(client.getQueryState(key("second-session"))?.isInvalidated, false);
  }
});

test("a previous Notes session cannot fill or invalidate the current list or editor cache", async () => {
  const client = new QueryClient();
  const id = "c0110d35-9d6c-4e27-bdcb-2d71f4c79f1f";
  const filter = { q: "shield", done: false, character: null, offset: 50 };
  const params = new URLSearchParams({ q: filter.q, offset: String(filter.offset), done: String(filter.done) });
  const list = { topic: "note_list", filter } as const;
  const detail = { topic: "note_detail", note: id } as const;
  const privateNote = { id, title: "Shield order", body: "Private pickup details", revision: 2 };
  const previous = new LiveViews();
  const previousPage = notePageKey("previous-session", params.toString());
  const previousDetail = noteDetailKey("previous-session", id);
  const currentPage = notePageKey("current-session", params.toString());
  const currentDetail = noteDetailKey("current-session", id);
  previous.add(list, (data) => client.setQueryData(previousPage, data));
  previous.add(detail, (data) => client.setQueryData(previousDetail, data));
  previous.receive(list, { notes: [privateNote], next_offset: null });
  previous.receive(detail, { note: privateNote });
  assert.equal(client.getQueryData(currentPage), undefined);
  assert.equal(client.getQueryData(currentDetail), undefined);
  assert.equal(client.getQueryData(notePageKey(null, params.toString())), undefined);

  const empty = { notes: [], next_offset: null };
  const absent = { note: null };
  await client.fetchQuery({ queryKey: currentPage, queryFn: async () => empty });
  await client.fetchQuery({ queryKey: currentDetail, queryFn: async () => absent });
  previous.receive(detail, { note: { ...privateNote, revision: 3 } });
  await client.invalidateQueries({ queryKey: notesKey("previous-session") });
  assert.deepEqual(client.getQueryData(currentPage), empty);
  assert.deepEqual(client.getQueryData(currentDetail), absent);
  for (const key of [currentPage, currentDetail]) {
    assert.equal(client.getQueryState(key)?.isInvalidated, false);
  }
  for (const key of [previousPage, previousDetail]) {
    assert.equal(client.getQueryState(key)?.isInvalidated, true);
  }
  client.clear();
});

test("combat subscriptions keep reporter scope and receive withdrawal", () => {
  const views = new LiveViews();
  const subject = { topic: "combat", character: 7 } as const;
  const sent: unknown[] = [];
  const received: unknown[] = [];
  const close = views.add(subject, (data, connected) => received.push([data, connected]));
  views.connect((requested) => sent.push(requested));
  assert.deepEqual(sent.at(-1), []);
  views.connect((requested) => sent.push(requested), ["combat"]);
  assert.deepEqual(sent.at(-1), [subject]);
  views.receive({ ...subject, character: 8 }, { reading: { hits: 5 } });
  const empty = { enabled: true, reported_at: 20, reading: { hits: 0 } };
  views.receive(subject, empty);
  views.receive(subject, null);
  assert.deepEqual(received, [[empty, true], [null, true]]);
  close();
  assert.deepEqual(sent.at(-1), []);
});

test("an inventory action receives only its reporter and receipt across reconnects", () => {
  const views = new LiveViews();
  const sort = { topic: "commands", character: 7, receipt: "c0110d35-9d6c-4e27-bdcb-2d71f4c79f1f" } as const;
  const list = { ...sort, receipt: null };
  const requested: unknown[] = [];
  const frames: unknown[] = [];
  const close = views.add(sort, (data, connected) => frames.push([data, connected]));
  views.connect((current) => requested.push(current), ["commands"]);
  assert.deepEqual(requested.at(-1), [sort]);
  const running = { commands: [{ id: sort.receipt, status: "dispatched" }] };
  const accepted = { commands: [{ id: sort.receipt, status: "done" }] };
  views.receive(list, running);
  views.receive({ ...sort, character: 8 }, running);
  views.receive({ ...sort, receipt: "84a7dfc4-4b71-4137-9181-ba7539d98c8c" }, running);
  assert.deepEqual(frames, []);
  views.receive(sort, running);
  views.disconnect();
  views.connect((current) => requested.push(current), ["commands"]);
  assert.deepEqual(requested.at(-1), [sort]);
  views.receive(sort, accepted);
  views.receive(sort, null);
  assert.deepEqual(frames, [[running, true], [undefined, false], [accepted, true], [null, true]]);
  close();
  assert.deepEqual(requested.at(-1), []);
});

test("route calculation frames target one request and reporter", () => {
  const views = new LiveViews();
  const outbound = { topic: "route_calculation", character: 7, request: "c0110d35-9d6c-4e27-bdcb-2d71f4c79f1f" } as const;
  const returning = { ...outbound, request: "84a7dfc4-4b71-4137-9181-ba7539d98c8c" };
  const requests: unknown[] = [];
  const received: unknown[] = [];
  const close = views.add(outbound, (data) => received.push(["outbound", data]));
  views.add(returning, (data) => received.push(["returning", data]));
  views.connect((current) => requests.push(current));
  assert.deepEqual(requests.at(-1), []);
  views.connect((current) => requests.push(current), ["route_calculation"]);
  assert.deepEqual(requests.at(-1), [outbound, returning]);
  views.receive({ ...outbound, character: 8 }, { status: "ready" });
  views.receive({ ...outbound, request: outbound.request.toUpperCase() }, { status: "running" });
  views.receive(returning, null);
  assert.deepEqual(received, [["outbound", { status: "running" }], ["returning", null]]);
  close();
  assert.deepEqual(requests.at(-1), [returning]);
});

test("batch receipt snapshots use the same ordered ID list across reconnects", () => {
  const views = new LiveViews();
  const first = "c0110d35-9d6c-4e27-bdcb-2d71f4c79f1f";
  const second = "84a7dfc4-a6eb-4502-8bf4-60225d30a011";
  const batch = { topic: "command_receipts", ids: [first, second] } as const;
  const requests: unknown[] = [];
  const states: unknown[] = [];
  const close = views.add(batch, (data, connected) => states.push([data, connected]));
  views.connect((current) => requests.push(current));
  assert.deepEqual(requests.at(-1), []);
  views.connect((current) => requests.push(current), ["command_receipts"]);
  assert.deepEqual(requests.at(-1), [batch]);
  views.receive({ ...batch, ids: [second, first] }, { commands: [second] });
  assert.deepEqual(states, []);
  views.receive({ ...batch, ids: [first.toUpperCase(), second] }, { commands: [first, second] });
  views.disconnect();
  views.connect((current) => requests.push(current), ["command_receipts"]);
  views.receive(batch, { commands: [] });
  assert.deepEqual(states, [[{ commands: [first, second] }, true], [undefined, false], [{ commands: [] }, true]]);
  close();
  assert.deepEqual(requests.at(-1), []);
});

test("item card subscriptions follow the exact character, source and slot", () => {
  const views = new LiveViews();
  const card = { topic: "item_card", character: 7, source: "carried", index: 13 } as const;
  const otherSource = { ...card, source: "storage" };
  const first: unknown[] = [];
  const second: unknown[] = [];
  const requests: unknown[] = [];
  const close = views.add(card, (data) => first.push(data));
  const closeOther = views.add(otherSource, (data) => second.push(data));
  views.connect((requested) => requests.push(requested));
  assert.deepEqual(requests.at(-1), []);
  views.connect((requested) => requests.push(requested), ["item_card"]);
  assert.deepEqual(requests.at(-1), [card, otherSource]);
  views.receive({ ...card, character: 8 }, { fingerprint: "other-character" });
  views.receive({ ...card, index: 14 }, { fingerprint: "other-slot" });
  views.receive(card, { fingerprint: "fresh" });
  views.receive(otherSource, null);
  assert.deepEqual(first, [{ fingerprint: "fresh" }]);
  assert.deepEqual(second, [null]);
  close();
  assert.deepEqual(requests.at(-1), [otherSource]);
  closeOther();
  assert.deepEqual(requests.at(-1), []);
});

test("notes keep each filter, page and open editor on its own subscription", () => {
  const views = new LiveViews();
  const filter = { q: "shield", done: false, character: "42", offset: 0 };
  const open = { topic: "note_list", filter } as const;
  const done = { ...open, filter: { ...filter, done: true } };
  const next = { ...open, filter: { ...filter, offset: 50 } };
  const detail = { topic: "note_detail", note: "3b65422d-a6eb-4502-8bf4-60225d30a011" } as const;
  const other = { ...detail, note: "3b65422d-a6eb-4502-8bf4-60225d30a012" };
  const sent: unknown[] = [];
  const listFrames: unknown[] = [];
  const detailFrames: unknown[] = [];
  const close = views.add(open, (data) => listFrames.push(data));
  const closeDetail = views.add(detail, (data) => detailFrames.push(data));
  views.connect((requested) => sent.push(requested), ["note_list", "note_detail"]);
  assert.deepEqual(sent.at(-1), [open, detail]);
  views.receive(done, { notes: [] });
  views.receive(next, { notes: [] });
  views.receive(other, { note: null });
  assert.deepEqual(listFrames, []);
  assert.deepEqual(detailFrames, []);
  const page = { notes: [], next_offset: null };
  views.receive(open, page);
  views.receive(detail, { note: null });
  assert.deepEqual(listFrames, [page]);
  assert.deepEqual(detailFrames, [{ note: null }]);
  closeDetail();
  assert.deepEqual(sent.at(-1), [open]);
  close();
  assert.deepEqual(sent.at(-1), []);
});

test("subscriptions are shared and reset while the socket reconnects", () => {
  const views = new LiveViews();
  const bag = { topic: "containers", character: 42, carried_and_worn: true } as const;
  const social = { topic: "social", character: 42 } as const;
  const snapshots: unknown[] = [];
  const twinSnapshots: unknown[] = [];
  const sent: unknown[] = [];
  const removeBag = views.add(bag, (data, connected) => snapshots.push([data, connected]));
  const removeSocial = views.add(social, () => {});
  views.connect((requested) => sent.push(requested));
  views.receive(bag, { containers: {} });
  const closeTwin = views.add(bag, (data, connected) => twinSnapshots.push([data, connected]));
  assert.deepEqual(sent, [[bag, social]]);
  assert.deepEqual(twinSnapshots, [[{ containers: {} }, true]]);
  removeBag();
  views.disconnect();
  assert.deepEqual(twinSnapshots.at(-1), [undefined, false]);
  views.connect((requested) => sent.push(requested));
  assert.deepEqual(sent.at(-1), [bag, social]);
  views.receive(bag, null);
  assert.deepEqual(twinSnapshots.at(-1), [null, true]);
  closeTwin();
  removeSocial();
  assert.deepEqual(sent.slice(-2), [[social], []]);
  assert.deepEqual(snapshots, [[{ containers: {} }, true]]);
});

test("alchemy subscriptions use only advertised topics and isolate their history windows", () => {
  const views = new LiveViews();
  const summary = { topic: "alchemy_summary", character: 42 } as const;
  const week = { topic: "alchemy_history", character: 42, range: "7d" } as const;
  const day = { ...week, range: "24h" } as const;
  const social = { topic: "social", character: 42 } as const;
  const sent: unknown[] = [];
  const weeklyFrames: unknown[] = [];
  const dailyFrames: unknown[] = [];
  views.add(summary, () => {});
  views.add(week, (data) => weeklyFrames.push(data));
  views.add(day, (data) => dailyFrames.push(data));
  views.add(social, () => {});
  views.connect((requested) => sent.push(requested));
  assert.deepEqual(sent.at(-1), [social]);
  views.disconnect();
  weeklyFrames.length = 0;
  dailyFrames.length = 0;
  views.connect((requested) => sent.push(requested), ["alchemy_summary", "alchemy_history", "social"]);
  assert.deepEqual(sent.at(-1), [summary, week, day, social]);
  views.receive(week, { count: 20, latest_id: 42 });
  views.receive(day, { count: 0, latest_id: null });
  assert.deepEqual(weeklyFrames, [{ count: 20, latest_id: 42 }]);
  assert.deepEqual(dailyFrames, [{ count: 0, latest_id: null }]);
});

test("character detail subscribes only on supporting servers and clears after revocation", () => {
  const views = new LiveViews();
  const character = { topic: "character", character: 42 } as const;
  const requests: unknown[] = [];
  const received: unknown[] = [];
  const close = views.add(character, (data, ready) => received.push([data, ready]));
  views.connect((requested) => requests.push(requested));
  assert.deepEqual(requests, [[]]);
  views.connect((requested) => requests.push(requested), ["character"]);
  assert.deepEqual(requests.at(-1), [character]);
  const detail = { character: { id: 42, reported_at: 20 }, access: "read" };
  views.receive(character, detail);
  views.receive(character, null);
  assert.deepEqual(received, [[detail, true], [null, true]]);
  close();
  assert.deepEqual(requests.at(-1), []);
});

test("Console Unique subscriptions keep All separate from a selected reporter", () => {
  const views = new LiveViews();
  const all = { topic: "console_uniques", character: null } as const;
  const reporter = { ...all, character: 42 } as const;
  const requests: unknown[] = [];
  const allFrames: unknown[] = [];
  const reporterFrames: unknown[] = [];
  const closeAll = views.add(all, (data) => allFrames.push(data));
  const closeReporter = views.add(reporter, (data) => reporterFrames.push(data));
  views.connect((requested) => requests.push(requested));
  assert.deepEqual(requests.at(-1), []);
  views.connect((requested) => requests.push(requested), ["console_uniques"]);
  assert.deepEqual(requests.at(-1), [all, reporter]);
  const allAnnouncements = { announcements: [{ id: 1, reporters: [{ id: 42 }, { id: 84 }] }] };
  const selectedAnnouncements = { announcements: [{ id: 1, reporters: [{ id: 42 }] }] };
  views.receive(all, allAnnouncements);
  views.receive(reporter, selectedAnnouncements);
  assert.deepEqual(allFrames, [allAnnouncements]);
  assert.deepEqual(reporterFrames, [selectedAnnouncements]);
  closeReporter();
  assert.deepEqual(requests.at(-1), [all]);
  closeAll();
  assert.deepEqual(requests.at(-1), []);
});

test("map event subscriptions isolate the period and each category", () => {
  const views = new LiveViews();
  const view = { topic: "map_events", character: 42, filter: { hours: 1, deaths: true, rares: false, equipment: false } } as const;
  const longer = { ...view, filter: { ...view.filter, hours: 6 } };
  const rares = { ...view, filter: { ...view.filter, rares: true } };
  const requested: unknown[] = [];
  const recent: unknown[] = [];
  const old: unknown[] = [];
  const rare: unknown[] = [];
  views.add(view, (frame) => recent.push(frame));
  views.add(longer, (frame) => old.push(frame));
  views.add(rares, (frame) => rare.push(frame));
  views.connect((views) => requested.push(views));
  assert.deepEqual(requested.at(-1), []);
  views.connect((views) => requested.push(views), ["map_events"]);
  assert.deepEqual(requested.at(-1), [view, longer, rares]);
  views.receive(view, { markers: [] });
  views.receive(longer, { markers: [{ kind: "death" }] });
  views.receive(rares, { markers: [{ kind: "rare_drop" }] });
  assert.deepEqual(recent, [{ markers: [] }]);
  assert.deepEqual(old, [{ markers: [{ kind: "death" }] }]);
  assert.deepEqual(rare, [{ markers: [{ kind: "rare_drop" }] }]);
});

test("Gold History scopes, day boundaries and measures have independent subscriptions", () => {
  const views = new LiveViews();
  const filter = { timezone: "UTC", days: 7, start: "00:00", basis: "selected", character: null, group: null } as const;
  const fleet = { topic: "gold_history", filter } as const;
  const targets = [
    fleet,
    { ...fleet, filter: { ...filter, character: 42 } },
    { ...fleet, filter: { ...filter, group: "c276af03-c87d-40ba-b107-76a09fa2ae04" } },
    { ...fleet, filter: { ...filter, timezone: "Europe/Istanbul" } },
    { ...fleet, filter: { ...filter, days: 14 } },
    { ...fleet, filter: { ...filter, start: "04:15" } },
    { ...fleet, filter: { ...filter, basis: "adjusted" as const } },
  ];
  const requested: unknown[] = [];
  const received = targets.map(() => [] as unknown[]);
  const close = targets.map((target, index) => views.add(target, (data) => received[index].push(data)));
  views.connect((subscriptions) => requested.push(subscriptions));
  assert.deepEqual(requested.at(-1), []);
  views.connect((subscriptions) => requested.push(subscriptions), ["gold_history"]);
  assert.deepEqual(requested.at(-1), targets);
  targets.forEach((target, index) => views.receive(target, { summary: { today: index } }));
  assert.deepEqual(received, targets.map((_, index) => [{ summary: { today: index } }]));
  close[1]();
  assert.deepEqual(requested.at(-1), targets.filter((_, index) => index !== 1));
});

test("schedule previews are bound to the exact target and recurrence", () => {
  const views = new LiveViews();
  const draft = {
    scope: "character", character: 4, target_binding: "checked-account", action: "return_to_town",
    time: "08:30", days: [1, 3], timezone: "UTC", enabled: true,
  } as const;
  const topic = "schedule_preview" as const;
  const targets = [
    { topic, draft },
    { topic, draft: { ...draft, target_binding: "linked-new-account" } },
    { topic, draft: { ...draft, action: "start_bot" } },
    { topic, draft: { ...draft, days: [2] } },
    { topic, draft: { ...draft, time: "09:30" } },
    { topic, draft: { ...draft, timezone: "Europe/Istanbul" } },
    { topic, draft: { ...draft, enabled: false } },
    { topic, draft: { ...draft, scope: "all_owned" as const, character: null, target_binding: null } },
  ];
  const requested: unknown[] = [];
  const received = targets.map(() => [] as unknown[]);
  const close = targets.map((target, index) => views.add(target, (data) => received[index].push(data)));
  views.connect((subscriptions) => requested.push(subscriptions), [topic]);
  assert.deepEqual(requested.at(-1), targets);
  targets.forEach((target, index) => views.receive(target, { eligible_now: index }));
  assert.deepEqual(received, targets.map((_, index) => [{ eligible_now: index }]));
  close[0]();
  views.receive(targets[0], { eligible_now: 123 });
  assert.deepEqual(received[0], [{ eligible_now: 0 }]);
});

test("today's Statistics frames stay with their character and time zone", () => {
  const views = new LiveViews();
  const utc = { topic: "statistics_today", character: 42, timezone: "UTC" } as const;
  const local = { ...utc, timezone: "America/New_York" };
  const another = { ...local, character: 84 };
  const received: unknown[] = [];
  views.add(utc, () => assert.fail("different time zone"));
  views.add(another, () => assert.fail("different reporter"));
  views.add(local, (data) => received.push(data));
  views.connect(() => {}, ["statistics_today"]);
  views.receive(local, { buckets: [{ at: 1800, xp_percent_per_hour: 0 }] });
  views.receive(local, null);
  assert.deepEqual(received, [{ buckets: [{ at: 1800, xp_percent_per_hour: 0 }] }, null]);
});

test("saved training maps isolate exact character, profile and area selections", () => {
  const views = new LiveViews();
  const target = { topic: "training_area_map", character: 42, selection: { profile: "", area: "North" } } as const;
  const received: unknown[] = [];
  views.add({ ...target, character: 84 }, () => assert.fail("different reporter"));
  views.add({ ...target, selection: { ...target.selection, profile: "Default" } }, () => assert.fail("different profile"));
  views.add({ ...target, selection: { ...target.selection, area: "north" } }, () => assert.fail("different area"));
  views.add(target, (data) => received.push(data));
  views.connect(() => {}, ["training_area_map"]);
  views.receive(target, { monsters: { nearby: 0 } });
  views.receive(target, null);
  assert.deepEqual(received, [{ monsters: { nearby: 0 } }, null]);
});

test("saved profile settings subscriptions keep panels and characters independent", () => {
  const views = new LiveViews();
  const target = { topic: "profile_settings", character: 42, panel: "training" } as const;
  const otherPanel = { ...target, panel: "protection" } as const;
  const otherCharacter = { ...target, character: 84 };
  const requested: unknown[] = [];
  const received: unknown[] = [];
  views.add(otherPanel, () => assert.fail("different panel"));
  views.add(otherCharacter, () => assert.fail("different reporter"));
  views.add(target, (data) => received.push(data));
  views.connect((views) => requested.push(views));
  assert.deepEqual(requested.at(-1), []);
  views.connect((views) => requested.push(views), ["profile_settings"]);
  assert.deepEqual(requested.at(-1), [otherPanel, otherCharacter, target]);
  views.receive(target, { profile: "Hunt", areas: [] });
  views.receive(target, null);
  assert.deepEqual(received, [{ profile: "Hunt", areas: [] }, null]);
});

test("saved item rule updates stay with their character and catalog", () => {
  const views = new LiveViews();
  const town = { topic: "saved_item_rules", character: 42, catalog: "town_buy" } as const;
  const trade = { ...town, catalog: "trade_items" } as const;
  const other = { ...town, character: 84 };
  const sent: unknown[] = [];
  const received: unknown[] = [];
  views.add(trade, () => assert.fail("different catalog"));
  views.add(other, () => assert.fail("different character"));
  views.add(town, (data) => received.push(data));
  views.connect((subscriptions) => sent.push(subscriptions));
  assert.deepEqual(sent.at(-1), []);
  views.connect((subscriptions) => sent.push(subscriptions), ["saved_item_rules"]);
  assert.deepEqual(sent.at(-1), [trade, other, town]);
  const marker = { status: "ready", revision: "current", editable: false, fresh: true };
  views.receive(town, marker);
  views.receive(town, null);
  assert.deepEqual(received, [marker, null]);
});

test("history subscriptions keep scopes separate and restore the marker after reconnect", () => {
  const views = new LiveViews();
  const all = { topic: "history_head", character: null } as const;
  const reporter = { ...all, character: 42 } as const;
  const requests: unknown[] = [];
  const fleet: unknown[] = [];
  const selected: unknown[] = [];
  views.add(all, (data, ready) => fleet.push([data, ready]));
  const close = views.add(reporter, (data, ready) => selected.push([data, ready]));
  views.connect((requested) => requests.push(requested));
  assert.deepEqual(requests.at(-1), []);
  views.connect((requested) => requests.push(requested), ["history_head"]);
  views.receive(all, { latest_id: 9 });
  views.receive(reporter, { latest_id: 7 });
  assert.deepEqual(fleet, [[{ latest_id: 9 }, true]]);
  assert.deepEqual(selected, [[{ latest_id: 7 }, true]]);
  views.disconnect();
  assert.deepEqual(fleet.at(-1), [undefined, false]);
  views.connect((requested) => requests.push(requested), ["history_head"]);
  assert.deepEqual(requests.at(-1), [all, reporter]);
  views.receive(all, { latest_id: 10 });
  assert.deepEqual(fleet.at(-1), [{ latest_id: 10 }, true]);
  close();
  assert.deepEqual(requests.at(-1), [all]);
});

test("the Deaths view negotiates its own scoped history marker", () => {
  const views = new LiveViews();
  const events = { topic: "history_head", character: 42 } as const;
  const deaths = { topic: "death_history_head", character: 42 } as const;
  const requests: unknown[] = [];
  const markers: unknown[] = [];
  views.add(events, () => {});
  views.add(deaths, (marker) => markers.push(marker));
  views.connect((requested) => requests.push(requested), ["history_head"]);
  assert.deepEqual(requests.at(-1), [events]);
  views.connect((requested) => requests.push(requested), ["history_head", "death_history_head"]);
  assert.deepEqual(requests.at(-1), [events, deaths]);
  views.receive(events, { latest_id: 9 });
  views.receive(deaths, { latest_id: 7 });
  assert.deepEqual(markers, [{ latest_id: 7 }]);
});

test("schedule subscriptions separate the list and two latest runs", () => {
  const views = new LiveViews();
  const list = { topic: "schedule_list" } as const;
  const daily = { topic: "schedule_run", schedule: "5464d8ca-20af-4bdc-88af-227d5520bc30" } as const;
  const weekend = { ...daily, schedule: "621dcf45-2ba2-44d3-9813-5ad8eac61a78" };
  const requests: unknown[] = [];
  const listFrames: unknown[] = [];
  const dailyFrames: unknown[] = [];
  const weekendFrames: unknown[] = [];
  views.add(list, (data) => listFrames.push(data));
  const closeDaily = views.add(daily, (data) => dailyFrames.push(data));
  views.add(weekend, (data) => weekendFrames.push(data));
  views.connect((requested) => requests.push(requested));
  assert.deepEqual(requests.at(-1), []);
  views.connect((requested) => requests.push(requested), ["schedule_list", "schedule_run"]);
  assert.deepEqual(requests.at(-1), [list, daily, weekend]);
  views.receive(list, { schedules: [] });
  views.receive(daily, { at: 90, commands: [] });
  views.receive(weekend, null);
  assert.deepEqual(listFrames, [{ schedules: [] }]);
  assert.deepEqual(dailyFrames, [{ at: 90, commands: [] }]);
  assert.deepEqual(weekendFrames, [null]);
  closeDaily();
  assert.deepEqual(requests.at(-1), [list, weekend]);
});

test("stall inventory snapshots follow the exact search and sort", () => {
  const views = new LiveViews();
  const first = { topic: "stall_inventory", character: 1,
    filter: { q: "Ébène: tonic", sort: "name", descending: false } } as const;
  const reverse = { ...first, filter: { ...first.filter, descending: true } };
  const searches: unknown[] = [];
  const firstFrames: unknown[] = [];
  const reverseFrames: unknown[] = [];
  const closeFirst = views.add(first, (data) => firstFrames.push(data));
  views.add(reverse, (data) => reverseFrames.push(data));
  views.connect((requested) => searches.push(requested));
  assert.deepEqual(searches.at(-1), []);
  views.connect((requested) => searches.push(requested), ["stall_inventory"]);
  assert.deepEqual(searches.at(-1), [first, reverse]);
  views.receive(first, { total: 2 });
  views.receive({ ...reverse, filter: { ...reverse.filter, q: "another search" } }, { total: 0 });
  views.receive(reverse, null);
  assert.deepEqual(firstFrames, [{ total: 2 }]);
  assert.deepEqual(reverseFrames, [null]);
  closeFirst();
  assert.deepEqual(searches.at(-1), [reverse]);
});

test("historical chart subscriptions scope marks and periods to one character", () => {
  const views = new LiveViews();
  const daily = { topic: "statistics_history", character: 1, selection: { kind: "range", range: "24h" } } as const;
  const weekly = { ...daily, selection: { kind: "range", range: "7d" } } as const;
  const marked = { ...daily, selection: { kind: "mark", mark: "5464d8ca-20af-4bdc-88af-227d5520bc30" } } as const;
  const changes: unknown[] = [];
  views.add(daily, (data) => changes.push(["daily", data]));
  views.add(weekly, (data) => changes.push(["weekly", data]));
  views.add(marked, (data) => changes.push(["mark", data]));
  views.connect(() => {}, ["statistics_history"]);
  views.receive(weekly, { sample_at: 90 });
  views.receive({ ...daily, character: 2 }, { sample_at: 100 });
  views.receive(marked, null);
  assert.deepEqual(changes, [["weekly", { sample_at: 90 }], ["mark", null]]);
});

test("dashboard view requests batch mount effects and restore the latest visible selection once", async () => {
  const messages: unknown[] = [];
  const sender = batchViewRequests((message) => messages.push(JSON.parse(message).views), true);
  const inbox = { topic: "alert_inbox" } as const;
  const list = { topic: "schedule_list" } as const;
  sender.update([inbox]);
  sender.update([inbox, list]);
  await Promise.resolve();
  sender.update([inbox, list]);
  await Promise.resolve();
  sender.setVisible(false);
  sender.update([list]);
  await Promise.resolve();
  sender.update([inbox]);
  await Promise.resolve();
  sender.setVisible(true);
  await Promise.resolve();
  assert.deepEqual(messages, [[inbox, list], [], [inbox]]);
});

test("background refreshes keep current content through outages and hide rejected data", () => {
  const data = { characters: [17] };
  for (const error of [null, new Error("disconnected"), new ApiError(503, "unavailable"), new ApiError(429, "busy")]) {
    assert.equal(readableQueryData({ data, error }), data);
    assert.equal(readableQueryData({ data: undefined, error }), undefined);
  }
  for (const status of [400, 401, 403, 404, 409]) {
    assert.equal(readableQueryData({ data, error: new ApiError(status, "rejected") }), undefined);
  }
});

test("losing authorization permanently discards that query's earlier successful read", async (t) => {
  const client = new QueryClient({ queryCache: dashboardQueryCache() });
  t.after(() => client.clear());
  let error: Error | undefined;
  const options = {
    queryKey: ["social", "17", "owner"],
    retry: false,
    queryFn: async () => {
      if (error) throw error;
      return { members: ["authorized"] };
    },
  };
  const observer = new QueryObserver(client, options);
  const unsubscribe = observer.subscribe(() => {});
  t.after(unsubscribe);
  assert.deepEqual((await observer.refetch()).data, { members: ["authorized"] });
  error = new ApiError(503, "temporarily unavailable");
  assert.deepEqual(readableQueryData(await observer.refetch()), { members: ["authorized"] });
  error = new ApiError(403, "revoked");
  assert.equal(readableQueryData(await observer.refetch()), undefined);
  assert.equal(client.getQueryData(options.queryKey), undefined);
  error = new Error("offline");
  assert.equal(readableQueryData(await observer.refetch()), undefined);
  error = undefined;
  assert.deepEqual(readableQueryData(await observer.refetch()), { members: ["authorized"] });
});
