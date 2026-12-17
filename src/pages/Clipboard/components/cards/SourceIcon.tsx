import type { CSSProperties, FC } from "react";
import { useState } from "react";
import AssetImage from "@/components/AssetImage";
import DeviceIcon from "@/components/DeviceIcon";
import { TYPE_ICONS } from "@/constants/typeIcons";
import type { ClipboardItem } from "@/types/clipboard";
import { cn } from "@/utils/cn";

/** The card's type color, set as `--card-tint` on the card root by `ShelfCard`. */
const TILE_STYLE: CSSProperties = { background: "var(--card-tint)" };

interface SourceIconProps {
  item: ClipboardItem;
  /** "From <device>" for a card received from another device. */
  from?: string;
  /** Code first, then `subKind ?? kind`: picks the tile's glyph. */
  typeKey: string;
}

/**
 * The large icon in the card header. First match wins: the device of a received card, the
 * source app's icon, a tile in the type color with the type glyph when the app has no icon or
 * its file fails to load. The tile carries the app name; without one (unknown source, or an app
 * id with no name) it is hidden from screen readers, since the header already names the type.
 */
const SourceIcon: FC<SourceIconProps> = (props) => {
  const { item, from, typeKey } = props;
  // Keyed by path, so a refreshed icon gets a new try without an effect.
  const [failedSrc, setFailedSrc] = useState<string>();

  const appName = item.sourceAppId ? item.sourceAppName : void 0;
  const iconSrc = item.sourceAppId ? item.sourceAppIconPath : void 0;

  const markIconFailed = () => {
    setFailedSrc(iconSrc);
  };

  if (from) {
    return (
      <DeviceIcon
        className="size-11 rounded-2.5 bg-ant-elevated p-2.5 shadow-md"
        label={from}
      />
    );
  }

  if (iconSrc && iconSrc !== failedSrc) {
    return (
      <AssetImage
        alt={appName ?? ""}
        className="size-11 drop-shadow-md"
        onError={markIconFailed}
        src={iconSrc}
      />
    );
  }

  const a11y = appName
    ? { "aria-label": appName, role: "img" }
    : { "aria-hidden": true };

  return (
    <span
      {...a11y}
      className="flex size-11 items-center justify-center rounded-2.5 text-ant-light-solid shadow-md"
      style={TILE_STYLE}
    >
      <i
        aria-hidden="true"
        className={cn(TYPE_ICONS[typeKey] ?? TYPE_ICONS.text, "size-6")}
      />
    </span>
  );
};

export default SourceIcon;
