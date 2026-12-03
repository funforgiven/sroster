import assert from "node:assert/strict";
import { test } from "node:test";
import { characterCopy, jobSuitStatusLabel } from "../src/lib/character-copy.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";

test("job suit status distinguishes missing telemetry from both observed states in all locales", () => {
  const item = "[Legion] İpek kıyafet";
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(characterCopy, locale);
    assert.equal(jobSuitStatusLabel(undefined, item, locale), t("jobSuitUnavailable"));
    assert.notEqual(jobSuitStatusLabel(undefined, item, locale), t("jobSuitOff"));
    assert.equal(jobSuitStatusLabel(false, undefined, locale), t("jobSuitOff"));
    assert.equal(jobSuitStatusLabel(true, item, locale), `${t("jobSuitOn")} · ${item}`);
  }
});
