import assert from "node:assert/strict";
import { test } from "node:test";
import { consoleLogRequest, visibleConsoleReporter } from "../src/lib/console-scope.ts";
import { consoleCopy } from "../src/lib/console-copy.ts";
import { copyFor, type Locale } from "../src/lib/locale.ts";

test("console reporter IDs follow current roster access", () => {
  const reporters = [{ id: 21 }, { id: 42 }];
  assert.equal(visibleConsoleReporter(reporters, "42"), "42");
  assert.equal(visibleConsoleReporter(reporters.slice(0, 1), "42"), "");
  assert.equal(visibleConsoleReporter([], "21"), "");
  assert.equal(visibleConsoleReporter(reporters, ""), "");
});

test("clear and restore affect the selected reporter and source filters", () => {
  const shown = { events: true, commands: true, log: true };
  const categories = new Set(["gold", "experience"]);
  const cleared = new Map<string, string>();
  const selected = consoleLogRequest("21", shown, categories, cleared);
  assert.deepEqual(Object.fromEntries(new URLSearchParams(selected.query)), {
    source: "all", log_categories: "experience,gold", character: "21",
  });
  cleared.set(selected.scope, "321.-40");
  const reordered = consoleLogRequest("21", shown, new Set(["experience", "gold"]), cleared);
  assert.equal(reordered.after, "321.-40");
  assert.equal(new URLSearchParams(reordered.query).get("after"), "321.-40");

  for (const other of [
    consoleLogRequest("", shown, categories, cleared),
    consoleLogRequest("42", shown, categories, cleared),
    consoleLogRequest("21", { ...shown, commands: false }, categories, cleared),
    consoleLogRequest("21", shown, new Set(["gold"]), cleared),
  ]) {
    assert.equal(other.after, undefined);
    assert.equal(new URLSearchParams(other.query).get("after"), null);
  }
  cleared.delete(selected.scope);
  assert.equal(consoleLogRequest("21", shown, categories, cleared).query, selected.query);
});

test("the Console distinguishes disabled sources from disabled native categories", () => {
  const shown = { events: false, commands: false, log: false };
  const request = consoleLogRequest("", shown, new Set(["gold"]), new Map());
  assert.deepEqual(Object.fromEntries(new URLSearchParams(request.query)), {
    source: "log", log_categories: "",
  });
  const native = { ...shown, log: true };
  const withoutCategories = consoleLogRequest("", native, new Set(), new Map());
  assert.equal(withoutCategories.query, request.query);
  assert.ok(request.emptySelection === "chooseLogSources");
  assert.ok(withoutCategories.emptySelection === "chooseLogCategories");
  for (const locale of ["en", "tr", "de", "es", "pt-BR"] as const satisfies readonly Locale[]) {
    const t = copyFor(consoleCopy, locale);
    const sourceHelp = t(request.emptySelection);
    const categoryHelp = t(withoutCategories.emptySelection);
    assert.ok(sourceHelp.includes(t("show")));
    assert.ok(categoryHelp.includes(t("show")) && categoryHelp.includes("phBot"));
    assert.notEqual(sourceHelp, categoryHelp);
    assert.notEqual(sourceHelp, t("empty"));
    assert.notEqual(categoryHelp, t("empty"));
  }
  for (const active of [
    consoleLogRequest("", native, new Set(["gold"]), new Map()),
    consoleLogRequest("", { ...native, events: true }, new Set(), new Map()),
    consoleLogRequest("", { ...native, commands: true }, new Set(), new Map()),
  ]) {
    assert.equal(active.emptySelection, null);
  }
});

test("native log availability notices are distinct from a quiet feed in every locale", () => {
  for (const locale of ["en", "tr", "de", "es", "pt-BR"] as const satisfies readonly Locale[]) {
    const t = copyFor(consoleCopy, locale);
    const notices = [t("logUnavailable"), t("logPartiallyAvailable"), t("logUnconfirmed")];
    for (const notice of notices) assert.ok(notice.includes("phBot"));
    assert.equal(new Set([...notices, t("empty")]).size, 4);
  }
});

test("critical console selection works across sources and keeps a separate clear cursor", async () => {
  const { criticalConsole, consoleDefaults, setChoice } = await import("../src/lib/console-preferences.ts");
  const { consoleTopicCopy } = await import("../src/lib/console-copy.ts");
  const saved = { ...consoleDefaults, revision: 3 };
  const critical = criticalConsole(saved);
  assert.equal(critical.revision, 3);
  assert.deepEqual(critical.sources, ["events","commands","log"]);
  assert.deepEqual(critical.topics, ["rare_items","levels","deaths","returns"]);
  assert.deepEqual(critical.log_categories, ["experience","town"]);
  assert.equal(saved.sources.includes("log"), false);
  const shown = { events: true, commands: true, log: true };
  const categories = new Set(critical.log_categories);
  const all = consoleLogRequest("8", shown, categories, new Map());
  const cleared = new Map([[all.scope, "211.2"]]);
  const selected = consoleLogRequest("8", shown, categories, cleared, critical.topics);
  assert.equal(selected.after, undefined);
  assert.equal(new URLSearchParams(selected.query).get("topics"), "deaths,levels,rare_items,returns");
  assert.equal(consoleLogRequest("8", shown, categories, cleared, critical.topics.toReversed()).query, selected.query);
  assert.equal(consoleLogRequest("8", shown, categories, cleared, []).emptySelection, "chooseTopics");
  assert.deepEqual(setChoice(critical.topics, "levels", false), ["rare_items","deaths","returns"]);
  for (const locale of ["en","tr","de","es","pt-BR"] as const) {
    const name = copyFor(consoleTopicCopy, locale);
    assert.equal(new Set(consoleDefaults.topics.map((topic) => name(topic))).size, consoleDefaults.topics.length);
    assert.ok(copyFor(consoleCopy, locale)("chooseTopics").includes(copyFor(consoleCopy, locale)("show")));
  }
});
