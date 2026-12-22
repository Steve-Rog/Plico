import { theme } from "antd";
import { type FC, useEffect, useRef } from "react";
import { cn } from "@/utils/cn";
import { prefersReducedMotion } from "@/utils/motion";
import { createDust, DUST_DRIFT_MS, dustTime, wrap } from "../../lib/dust";

const DUST = createDust();
/** About 30 frames per second are enough for grains this slow. */
const FRAME_MS = 32;

interface SecretDustProps {
  /** The dust drifts; otherwise it lies still. */
  isDrifting: boolean;
  /** The text is being read: the dust scatters and fades. */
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

    const draw = (seconds: number) => {
      context.clearRect(0, 0, width, height);
      for (const grain of DUST) {
        const x = wrap(grain.x * width + grain.driftX * seconds, width);
        const y = wrap(grain.y * height + grain.driftY * seconds, height);
        const twinkle = 0.7 + 0.3 * Math.sin(grain.phase + seconds * 2);

        context.globalAlpha = grain.alpha * twinkle;
        context.beginPath();
        context.arc(x, y, grain.radius, 0, Math.PI * 2);
        context.fill();
      }
    };

    const startedFrom = driftedRef.current;
    draw(startedFrom);
    if (!isDrifting || prefersReducedMotion()) return;

    const startedAt = performance.now();
    let drawnAt = startedAt;
    let frame = 0;

    const drift = (now: number) => {
      const elapsed = now - startedAt;
      if (now - drawnAt >= FRAME_MS || elapsed >= DUST_DRIFT_MS) {
        drawnAt = now;
        driftedRef.current = startedFrom + dustTime(elapsed);
        draw(driftedRef.current);
      }

      if (elapsed < DUST_DRIFT_MS) frame = window.requestAnimationFrame(drift);
    };
    frame = window.requestAnimationFrame(drift);

    return () => {
      window.cancelAnimationFrame(frame);
    };
  }, [color, isDrifting]);

  return (
    <canvas
      className={cn(
        "pointer-events-none absolute inset-0 size-full transition-[opacity,scale] duration-200 ease-out motion-reduce:transition-none",
        { "scale-115 opacity-0": isScattered },
      )}
      ref={canvasRef}
    />
  );
};

export default SecretDust;
