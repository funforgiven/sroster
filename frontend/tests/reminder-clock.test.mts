import assert from "node:assert/strict";
import test from "node:test";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";
import { notesCopy } from "../src/lib/notes-copy.ts";
import { formatReminderClock, reminderClockOccurrences } from "../src/lib/reminder-clock.ts";

function inZone(zone: string, check: () => void) {
  const priorZone = process.env.TZ;
  process.env.TZ = zone;
  try {
    check();
  } finally {
    if (priorZone === undefined) delete process.env.TZ;
    else process.env.TZ = priorZone;
  }
}

const seconds = (utc: string) => Date.parse(utc) / 1000;

test("clock reminders reject missing local times and preserve the surrounding instants", () => {
  inZone("America/New_York", () => {
    assert.deepEqual(reminderClockOccurrences("2026-03-08T02:30"), { status: "skipped" });
    assert.deepEqual(reminderClockOccurrences("2026-03-08T01:59"), {
      status: "ready", timestamps: [seconds("2026-03-08T06:59:00Z")],
    });
    assert.deepEqual(reminderClockOccurrences("2026-03-08T03:00"), {
      status: "ready", timestamps: [seconds("2026-03-08T07:00:00Z")],
    });
    assert.deepEqual(reminderClockOccurrences("2026-02-30T15:00"), { status: "invalid" });
    assert.deepEqual(reminderClockOccurrences(""), { status: "empty" });
  });
});

test("clock reminders offer both occurrences with distinct localized offsets", () => {
  inZone("America/New_York", () => {
    const first = seconds("2026-11-01T05:30:00Z");
    const second = seconds("2026-11-01T06:30:00Z");
    assert.deepEqual(reminderClockOccurrences("2026-11-01T01:30"), { status: "ready", timestamps: [first, second] });
    for (const locale of Object.keys(localeNames) as Locale[]) {
      const t = copyFor(notesCopy, locale);
      const early = formatReminderClock(first, locale);
      const late = formatReminderClock(second, locale);
      assert.notEqual(early, late, locale);
      assert.match(early, /[-−]4\b/, locale);
      assert.match(late, /[-−]5\b/, locale);
      assert.ok(t("clockAt", { time: late }).includes(late), locale);
    }
  });
});

test("clock reminders handle half-hour transitions and fixed fractional offsets", () => {
  inZone("Australia/Lord_Howe", () => {
    assert.deepEqual(reminderClockOccurrences("2026-04-05T01:45"), {
      status: "ready", timestamps: [seconds("2026-04-04T14:45:00Z"), seconds("2026-04-04T15:15:00Z")],
    });
    assert.deepEqual(reminderClockOccurrences("2026-10-04T02:15"), { status: "skipped" });
  });
  inZone("Asia/Kathmandu", () => {
    assert.deepEqual(reminderClockOccurrences("2026-12-02T14:30:45"), {
      status: "ready", timestamps: [seconds("2026-12-02T08:45:45Z")],
    });
  });
  inZone("UTC", () => {
    assert.deepEqual(reminderClockOccurrences("1970-01-01T00:00"), { status: "invalid" });
    assert.deepEqual(reminderClockOccurrences("1970-01-01T00:00:01"), { status: "ready", timestamps: [1] });
  });
});
