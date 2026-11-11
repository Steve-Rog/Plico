/**
 * CSS `linear()` easing that follows a lightly damped spring: it overshoots the target a little
 * (about 3%) and settles, like iOS sheets. Built once from the spring equation.
 *
 * `damping` is the damping ratio (below 1 overshoots), `frequency` the angular frequency over the
 * whole animation.
 */
const buildSpringEasing = (damping = 0.75, frequency = 11, steps = 36) => {
  const dampedFrequency = frequency * Math.sqrt(1 - damping * damping);
  const points: string[] = [];

  for (let step = 0; step <= steps; step++) {
    const time = step / steps;
    const decay = Math.exp(-damping * frequency * time);
    const value =
      1 -
      decay *
        (Math.cos(dampedFrequency * time) +
          ((damping * frequency) / dampedFrequency) *
            Math.sin(dampedFrequency * time));

    points.push(step === steps ? "1" : value.toFixed(4));
  }

  return `linear(${points.join(", ")})`;
};

export const SPRING_EASING = buildSpringEasing();
