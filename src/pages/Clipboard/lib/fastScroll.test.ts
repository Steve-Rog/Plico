import { describe, expect, it } from "vitest";
import { CARD_INSET, CARD_STEP } from "./cardLayout";
import {
  centerIndex,
  FAST_SCROLL_SPEED,
  FAST_SCROLL_WINDOW_MS,
  isFastScroll,
  isLongJump,
  recordScroll,
  type ScrollSample,
  scrollSpeed,
} from "./fastScroll";

/**
 * Feeds one reading per frame, moving `pxPerFrame` each time, like a steady scroll at 60 Hz.
 */
function steadyScroll(pxPerFrame: number, frames: number, frameMs = 16) {
  let samples: ScrollSample[] = [];
  for (let frame = 0; frame <= frames; frame += 1) {
    samples = recordScroll(samples, {
      left: frame * pxPerFrame,
      time: 1000 + frame * frameMs,
    });
  }

  return samples;
}

describe("recordScroll", () => {
  it("keeps the last window and the reading before it", () => {
    const samples = steadyScroll(10, 20);

    expect(samples[0]?.time).toBeLessThanOrEqual(1320 - FAST_SCROLL_WINDOW_MS);
    expect(samples[1]?.time).toBeGreaterThan(1320 - FAST_SCROLL_WINDOW_MS);
    expect(samples[samples.length - 1]).toEqual({ left: 200, time: 1320 });
  });

  it("starts a new run after a pause longer than the window", () => {
    const samples = recordScroll([{ left: 0, time: 1000 }], {
      left: 900,
      time: 1000 + FAST_SCROLL_WINDOW_MS + 1,
    });

    expect(samples).toEqual([{ left: 900, time: 1101 }]);
  });

  it("starts a new run when the clock goes back", () => {
    const samples = recordScroll([{ left: 0, time: 5000 }], {
      left: 10,
      time: 10,
    });

    expect(samples).toEqual([{ left: 10, time: 10 }]);
  });
});

describe("scrollSpeed", () => {
  it("is zero without two readings", () => {
    expect(scrollSpeed([])).toBe(0);
    expect(scrollSpeed([{ left: 900, time: 0 }])).toBe(0);
  });

  it("measures a steady scroll in px/s, whatever the frame rate", () => {
    expect(scrollSpeed(steadyScroll(30, 20, 16))).toBeCloseTo(1875);
    expect(scrollSpeed(steadyScroll(15, 40, 8))).toBeCloseTo(1875);
    expect(scrollSpeed(steadyScroll(31, 20, 17))).toBeCloseTo(1823.5, 1);
  });

  it("reads a scroll back to the start like one forward", () => {
    const samples = recordScroll([{ left: 900, time: 0 }], {
      left: 600,
      time: 50,
    });

    expect(scrollSpeed(samples)).toBe(3000);
  });
});

describe("isFastScroll", () => {
  it("shows the pill only above the threshold", () => {
    // 18 px every 10 ms is exactly 1800 px/s.
    expect(isFastScroll(steadyScroll(18, 20, 10))).toBe(false);
    expect(isFastScroll(steadyScroll(19, 20, 10))).toBe(true);
    expect(isFastScroll(steadyScroll(5, 200))).toBe(false);
  });

  it("does not take one frame for a fast scroll", () => {
    const samples = recordScroll([{ left: 0, time: 1000 }], {
      left: 60,
      time: 1016,
    });

    // 60 px in 16 ms is 3750 px/s, but only 600 px/s over the window.
    expect(isFastScroll(samples)).toBe(false);
  });

  it("ignores an instant jump after a pause", () => {
    let samples = recordScroll([], { left: 0, time: 1000 });
    samples = recordScroll(samples, { left: 30 * CARD_STEP, time: 4000 });
    samples = recordScroll(samples, { left: 30 * CARD_STEP + 20, time: 4016 });

    expect(scrollSpeed(samples)).toBeLessThan(FAST_SCROLL_SPEED);
  });
});

describe("isLongJump", () => {
  it("counts more than three cards either way", () => {
    expect(isLongJump(0, 3)).toBe(false);
    expect(isLongJump(0, 4)).toBe(true);
    expect(isLongJump(10, 6)).toBe(true);
    expect(isLongJump(10, 7)).toBe(false);
  });
});

describe("centerIndex", () => {
  it("finds the slot under the middle of the viewport", () => {
    expect(centerIndex(0, 1440)).toBe(2);
    expect(centerIndex(CARD_STEP * 10, 1440)).toBe(12);
  });

  it("gives each card the gap after it, like the slots", () => {
    const width = 2 * CARD_INSET;

    expect(centerIndex(0, width)).toBe(0);
    expect(centerIndex(CARD_STEP - 1, width)).toBe(0);
    expect(centerIndex(CARD_STEP, width)).toBe(1);
  });

  it("stays on the first card when the list bounces past its start", () => {
    expect(centerIndex(-200, 100)).toBe(0);
  });
});
