/** Same number for every secret: the dust must not tell how long the text is. */
const GRAIN_COUNT = 800;
/** Fixed, so every covered card shows the same dust. */
const SEED = 0x51ab;
/** Largest drift of a grain, in px per second. */
const MAX_DRIFT = 14;

/** How long the dust of a highlighted card drifts, and how long it takes to come to rest, ms. */
export const DUST_DRIFT_MS = 12_000;
const DUST_REST_MS = 2_000;

export interface DustGrain {
  /** Place at rest, as fractions of the card body. */
  x: number;
  y: number;
  /** Drift in px per second. */
  driftX: number;
  driftY: number;
  radius: number;
  alpha: number;
  /** Where the twinkle starts, in radians. */
  phase: number;
}

/**
 * The grains of the dust: always the same ones, spread over the whole card body.
 */
export function createDust(): DustGrain[] {
  const random = seededRandom(SEED);

  return Array.from({ length: GRAIN_COUNT }, () => {
    return {
      alpha: 0.25 + random() * 0.6,
      driftX: (random() * 2 - 1) * MAX_DRIFT,
      driftY: (random() * 2 - 1) * MAX_DRIFT,
      phase: random() * Math.PI * 2,
      radius: 0.5 + random() * 0.8,
      x: random(),
      y: random(),
    };
  });
}

/**
 * Seconds the dust has drifted `elapsedMs` after it started: it slows down over the last
 * `DUST_REST_MS` and then stays still, so a pinned shelf does not draw forever.
 */
export function dustTime(elapsedMs: number) {
  const slowingFrom = DUST_DRIFT_MS - DUST_REST_MS;
  if (elapsedMs <= slowingFrom) return Math.max(0, elapsedMs) / 1000;

  const slowing = Math.min(elapsedMs, DUST_DRIFT_MS) - slowingFrom;

  return (slowingFrom + slowing - slowing ** 2 / (2 * DUST_REST_MS)) / 1000;
}

/**
 * Moves `value` back inside 0…`size`: a grain that leaves one side comes in from the other.
 */
export function wrap(value: number, size: number) {
  return ((value % size) + size) % size;
}

/**
 * Small deterministic generator (mulberry32) of numbers in 0…1.
 */
function seededRandom(seed: number) {
  let state = seed;

  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;

    return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32;
  };
}
