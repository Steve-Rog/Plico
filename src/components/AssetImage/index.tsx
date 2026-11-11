import { convertFileSrc } from "@tauri-apps/api/core";
import type { FC, ImgHTMLAttributes } from "react";
import { cn } from "@/utils/cn";

interface AssetImageProps
  extends Omit<ImgHTMLAttributes<HTMLImageElement>, "src"> {
  src?: string | null;
  protocol?: string;
}

/**
 * Renders a local file image through Tauri: takes a file path and turns it into a URL the
 * webview can load.
 */
const AssetImage: FC<AssetImageProps> = (props) => {
  const { alt, protocol, src, className, ...rest } = props;

  if (!src) return null;

  return (
    <img
      alt={alt}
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
