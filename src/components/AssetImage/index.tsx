import { convertFileSrc } from "@tauri-apps/api/core";
import {
  type FC,
  type ImgHTMLAttributes,
  type SyntheticEvent,
  useState,
} from "react";
import { cn } from "@/utils/cn";
import { animationTiming } from "@/utils/motion";

/** An image that loads sooner than this after mounting came from the cache: it never fades. */
const FADE_IN_AFTER_MS = 50;

/**
 * Milliseconds on the page's monotonic clock.
 */
const readNow = () => {
  return performance.now();
};

interface AssetImageProps
  extends Omit<ImgHTMLAttributes<HTMLImageElement>, "src"> {
  src?: string | null;
  protocol?: string;
  /**
   * Fade in on load when the load ends more than 50 ms after mounting, so cached images never
   * blink; a `src` that arrives later (a new thumbnail) fades too. Content images only, not icons.
   */
  fadeIn?: boolean;
}

/**
 * Renders a local file image through Tauri: takes a file path and turns it into a URL the
 * webview can load.
 */
const AssetImage: FC<AssetImageProps> = (props) => {
  const {
    alt,
    protocol,
    src,
    className,
    fadeIn = false,
    onLoad,
    ...rest
  } = props;
  const [mountedAt] = useState(readNow);

  const handleLoad = (event: SyntheticEvent<HTMLImageElement>) => {
    onLoad?.(event);

    if (!fadeIn || readNow() - mountedAt <= FADE_IN_AFTER_MS) return;

    event.currentTarget.animate(
      [{ opacity: 0 }, { opacity: 1 }],
      animationTiming("fade", "linear"),
    );
  };

  if (!src) return null;

  return (
    <img
      alt={alt}
      onLoad={handleLoad}
      src={toAssetUrl(src, protocol)}
      {...rest}
      className={cn("pointer-events-none", className)}
    />
  );
};

/**
 * Turns a local file path into a webview URL; an empty path gives an empty string, no error.
 */
const toAssetUrl = (filePath?: string | null, protocol?: string) => {
  if (!filePath) return "";

  if (!protocol) return convertFileSrc(filePath);

  return convertFileSrc(filePath, protocol);
};

export default AssetImage;
