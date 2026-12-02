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
