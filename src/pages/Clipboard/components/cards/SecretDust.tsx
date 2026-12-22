import { theme } from "antd";
import { type FC, useEffect, useRef } from "react";
import { prefersReducedMotion } from "@/utils/motion";
import {
  createDust,
  DUST_DRIFT_MS,
  dustTime,
  placeGrain,
  scatterAt,
} from "../../lib/dust";

const DUST = createDust();
/** About 30 frames per second are enough for grains this slow. */
const FRAME_MS = 32;
/** The dust blows away fast, so the text can be read at once, and gathers again more softly. */
const SCATTER_MS = 240;
const GATHER_MS = 420;

interface SecretDustProps {
  /** The dust drifts; otherwise it lies still. */
  isDrifting: boolean;
  /** The text is being read: the dust blows away. */
  isScattered: boolean;
}

/**
 * The dust over a covered secret. It knows nothing about the text, not even its length.
 */
const SecretDust: FC<SecretDustProps> = (props) => {
  const { isDrifting, isScattered } = props;
  const { token } = theme.useToken();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  /** Seconds drifted so far: the dust goes on from where it stopped. */
  const driftedRef = useRef(0);
  /** 0 gathered … 1 blown away, as last drawn. */
  const scatterRef = useRef(isScattered ? 1 : 0);
  const color = token.colorText;

  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;

    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    if (width === 0 || height === 0) return;

    canvas.width = width * window.devicePixelRatio;
    canvas.height = height * window.devicePixelRatio;
    context.scale(window.devicePixelRatio, window.devicePixelRatio);
    context.fillStyle = color;

    const draw = () => {
      context.clearRect(0, 0, width, height);
      if (scatterRef.current >= 1) return;

      for (const grain of DUST) {
        const { alpha, x, y } = placeGrain(
          grain,
          driftedRef.current,
          scatterRef.current,
          width,
          height,
        );

        context.globalAlpha = alpha;
        context.beginPath();
        context.arc(x, y, grain.radius, 0, Math.PI * 2);
        context.fill();
      }
    };

    const scatterTo = isScattered ? 1 : 0;
    if (prefersReducedMotion()) {
      scatterRef.current = scatterTo;
      draw();
      return;
    }

    draw();
    const scatterFrom = scatterRef.current;
    const scatterMs =
      scatterFrom === scatterTo ? 0 : isScattered ? SCATTER_MS : GATHER_MS;
    const driftMs = isDrifting ? DUST_DRIFT_MS : 0;
    const totalMs = Math.max(driftMs, scatterMs);
    if (totalMs === 0) return;

    const driftedFrom = driftedRef.current;
    const startedAt = performance.now();
    let drawnAt = startedAt;
    let frame = 0;

    const animate = (now: number) => {
      // The first frame can carry a time earlier than `startedAt`.
      const elapsed = Math.max(0, now - startedAt);
      const isScattering = elapsed < scatterMs;
      if (
        isScattering ||
        scatterRef.current !== scatterTo ||
        now - drawnAt >= FRAME_MS ||
        elapsed >= totalMs
      ) {
        scatterRef.current = scatterAt(
          elapsed,
          scatterMs,
          scatterFrom,
          scatterTo,
        );
        if (isDrifting) driftedRef.current = driftedFrom + dustTime(elapsed);
        drawnAt = now;
        draw();
      }

      // Once blown away there is nothing left to draw, unless it is gathering again.
      const isGone = isScattered && scatterRef.current >= 1;
      if (elapsed < totalMs && !isGone)
        frame = window.requestAnimationFrame(animate);
    };
    frame = window.requestAnimationFrame(animate);

    return () => {
      window.cancelAnimationFrame(frame);
    };
  }, [color, isDrifting, isScattered]);

  return (
    <canvas
      className="pointer-events-none absolute inset-0 size-full"
      ref={canvasRef}
    />
  );
};

export default SecretDust;
