import { createInstance } from "i18next";
import { beforeAll, describe, expect, it } from "vitest";
import clipboard from "@/locales/it-IT/clipboard.json";
import { CARD_STEP } from "./cardLayout";
import {
  getTimelineMode,
  stickyLabel,
  type TimelineMode,
  timelineBucket,
} from "./timeline";

const locale = "it-IT";
const i18n = createInstance();

beforeAll(async () => {
  await i18n.init({ lng: locale, resources: { [locale]: { clipboard } } });
});

function december(day: number, hour = 12, minute = 0) {
  return new Date(2026, 11, day, hour, minute);
}

function label(
  created: Date,
  now: Date,
  mode: TimelineMode = "createdAt",
  updated = created,
  isPinned = false,
) {
  return timelineBucket(
    {
      createdAt: created.toISOString(),
      isPinned,
      updatedAt: updated.toISOString(),
    },
    mode,
    now,
    locale,
    i18n.getFixedT(locale, "clipboard"),
  )?.label;
}

describe("timeline buckets", () => {
  const now = december(18, 23, 30);

  it.each([
    [december(18, 23, 20), "Adesso"],
    [december(18, 23, 19), "Stasera"],
    [december(18, 18), "Stasera"],
    [december(18, 17, 59), "Oggi pomeriggio"],
    [december(18, 12), "Oggi pomeriggio"],
    [december(18, 11, 59), "Stamattina"],
    [december(18, 5), "Stamattina"],
    [december(18, 4, 59), "Stanotte"],
    [december(18, 0), "Stanotte"],
    [december(17), "Ieri"],
    [december(16), "Mercoledì"],
    [december(12), "Sabato"],
    [december(11), "Settimana scorsa"],
    [december(5), "Settimana scorsa"],
    [december(4), "Questo mese"],
    [new Date(2026, 10, 4), "Novembre"],
    [new Date(2025, 11, 4), "Dicembre 2025"],
  ] as const)("groups %s as %s", (date, expected) => {
    expect(label(date, now)).toBe(expected);
  });

  it("uses calendar days while keeping the newest group across midnight", () => {
    expect(label(december(17, 23, 57), december(18, 0, 7))).toBe("Adesso");
    expect(label(december(17, 23, 56), december(18, 0, 7))).toBe("Ieri");
  });

  it("keeps copies made after `now` (the shelf stayed open) in the newest group", () => {
    expect(label(december(19, 0, 30), december(18, 23, 55))).toBe("Adesso");
  });

  it("counts days and months across a year change", () => {
    const newYear = new Date(2027, 0, 2, 9);

    expect(label(december(31, 20), newYear)).toBe("Giovedì");
    expect(label(new Date(2027, 0, 1, 20), newYear)).toBe("Ieri");
    expect(label(december(22), newYear)).toBe("Settimana scorsa");
    expect(label(december(19), newYear)).toBe("Dicembre 2026");
  });

  it("uses the last use date, the copy date or no grouping based on the sort", () => {
    const updated = december(18, 23, 25);
    const copied = december(17);

    expect(
      label(copied, now, getTimelineMode({ sort: "updatedAtDesc" }), updated),
    ).toBe("Adesso");
    expect(
      label(copied, now, getTimelineMode({ sort: "createdAtDesc" }), updated),
    ).toBe("Ieri");
    expect(
      label(copied, now, getTimelineMode({ sort: "useCountDesc" }), updated),
    ).toBe(void 0);
  });

  it("keeps a pinned group except in copy order or when labels are off", () => {
    const copied = december(17);
    const updated = december(18, 23, 25);
    const copyOrder = getTimelineMode({
      copyOrder: true,
      sort: "useCountDesc",
    });

    expect(label(copied, now, "updatedAt", updated, true)).toBe("Fissati");
    expect(label(copied, now, "createdAt", updated, true)).toBe("Fissati");
    expect(label(copied, now, copyOrder, updated, true)).toBe("Ieri");
    expect(label(copied, now, null, updated, true)).toBe(void 0);
  });
});

describe("sticky timeline label", () => {
  const starts = [
    { index: 0, label: "Adesso" },
    { index: 2, label: "Ieri" },
    { index: 4, label: "Sabato" },
  ];

  it("stays fixed inside a group until the next label is within 16 px", () => {
    const next = 2 * CARD_STEP;

    expect(stickyLabel(CARD_STEP, starts, 40)).toEqual({
      label: "Adesso",
      offset: 0,
    });
    expect(stickyLabel(next - 56, starts, 40)).toEqual({
      label: "Adesso",
      offset: 0,
    });
    expect(stickyLabel(next - 50, starts, 40)).toEqual({
      label: "Adesso",
      offset: -6,
    });
    expect(stickyLabel(next, starts, 40)).toEqual({ label: "Ieri", offset: 0 });
  });

  it("stays fixed for the last group and hides when the current data is missing", () => {
    expect(stickyLabel(5 * CARD_STEP, starts, 40)).toEqual({
      label: "Sabato",
      offset: 0,
    });
    expect(stickyLabel(0, starts.slice(1), 40)).toBeNull();
    expect(stickyLabel(0, [], 40)).toBeNull();
  });
});
