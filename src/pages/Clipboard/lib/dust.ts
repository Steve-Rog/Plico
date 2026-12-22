/** Same number for every secret: the dust must not tell how long the text is. */
const GRAIN_COUNT = 900;
/** Fixed, so every covered card shows the same dust. */
const SEED = 0x51ab;
/** Farthest a grain floats from its place at rest, px. */
const MAX_FLOAT = 16;
/** Share of the card along each side where the grains fade to nothing. */
const EDGE_FADE = 0.2;
/** How far a grain is blown away from the middle when the text shows, times its distance. */
const SCATTER_REACH = 0.9;

/** How long the dust of a highlighted card drifts, and how long it takes to come to rest, ms. */
export const DUST_DRIFT_MS = 12_000;
const DUST_REST_MS = 2_000;

/**
 * The puffs the cloud is made of, as fractions of the card body: off-center and of different
 * sizes, so its outline has no straight side.
 */
const PUFFS = [
  { share: 0.38, spreadX: 0.13, spreadY: 0.13, x: 0.36, y: 0.42 },
  { share: 0.34, spreadX: 0.14, spreadY: 0.12, x: 0.63, y: 0.55 },
  { share: 0.16, spreadX: 0.09, spreadY: 0.1, x: 0.56, y: 0.3 },
  { share: 0.12, spreadX: 0.2, spreadY: 0.18, x: 0.5, y: 0.5 },
];

export interface DustGrain {
  /** Place at rest, as fractions of the card body. */
  x: number;
  y: number;
  /** Farthest float from that place on each axis, px. */
  floatX: number;
  floatY: number;
  /** Speed of the float, in radians per second. */
  speed: number;
  radius: number;
  alpha: number;
  /** Where the float and the twinkle start, in radians. */
  phase: number;
}

/**
 * The grains of the dust: always the same ones, gathered in a cloud that thins out well before
 * the sides of the card body.
 */
export function createDust(): DustGrain[] {
  const random = seededRandom(SEED);

  return Array.from({ length: GRAIN_COUNT }, () => {
    const puff = pickPuff(random());
    const [gaussX, gaussY] = gaussianPair(random(), random());
    const x = clamp01(puff.x + gaussX * puff.spreadX);
    const y = clamp01(puff.y + gaussY * puff.spreadY);
    // A few large bright grains among many fine ones.
    const size = random() ** 3;

    return {
      alpha: (0.3 + random() * 0.6) * edgeFade(x) * edgeFade(y),
      floatX: (random() * 2 - 1) * MAX_FLOAT,
      floatY: (random() * 2 - 1) * MAX_FLOAT,
      phase: random() * Math.PI * 2,
      radius: 0.45 + size * 1.1,
      speed: 0.25 + random() * 0.55,
      x,
      y,
    };
  });
}

/**
 * Where a grain is after `seconds` of drift, in px, and how strongly it shows. `scatter` goes from
 * 0 (gathered) to 1 (blown away from the middle, gone).
 */
export function placeGrain(
  grain: DustGrain,
  seconds: number,
  scatter: number,
  width: number,
  height: number,
) {
  const angle = grain.phase + seconds * grain.speed;
  const push = scatter * SCATTER_REACH;
  const twinkle = 0.75 + 0.25 * Math.sin(grain.phase + seconds * 2);

  return {
    alpha: grain.alpha * twinkle * (1 - scatter),
    x:
      (grain.x + (grain.x - 0.5) * push) * width +
      Math.sin(angle) * grain.floatX,
    y:
      (grain.y + (grain.y - 0.5) * push) * height +
      Math.cos(angle) * grain.floatY,
  };
}

/**
 * How far the dust is blown away `elapsedMs` into a move that takes `durationMs`: quick at first,
 * then softer.
 */
export function scatterAt(
  elapsedMs: number,
  durationMs: number,
  from: number,
  to: number,
) {
  if (elapsedMs >= durationMs) return to;

  const part = Math.max(0, elapsedMs) / durationMs;

  return from + (to - from) * (1 - (1 - part) ** 3);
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
 * 0 at either side of the card, 1 from `EDGE_FADE` inwards, without a visible step.
 */
function edgeFade(place: number) {
  const inside = clamp01(Math.min(place, 1 - place) / EDGE_FADE);

  return inside * inside * (3 - 2 * inside);
}

function clamp01(value: number) {
  return Math.min(1, Math.max(0, value));
}

function pickPuff(pick: number) {
  let left = pick;
  for (const puff of PUFFS) {
    left -= puff.share;
    if (left < 0) return puff;
  }

  return PUFFS[0];
}

/**
 * Two normally distributed numbers from two uniform ones (Box-Muller).
 */
function gaussianPair(first: number, second: number) {
  const distance = Math.sqrt(-2 * Math.log(1 - first));
  const angle = second * Math.PI * 2;

  return [distance * Math.cos(angle), distance * Math.sin(angle)];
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
