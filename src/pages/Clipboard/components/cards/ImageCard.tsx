import type { CSSProperties, FC } from "react";
import { useSnapshot } from "valtio";
import AssetImage from "@/components/AssetImage";
import { THUMBNAIL_MAX_SIDE } from "@/constants/images";
import { settingsState } from "@/stores/settings";
import type { ClipboardItem } from "@/types/clipboard";

/**
 * Image card of the vertical list, also the preview of a files card with one image file: shows
 * the thumbnail Rust prepared in `imageThumbnailPath`.
 * The box is sized before the thumbnail exists or loads, so the row does not grow when it
 * arrives: from the stored width / height when known, else the max height. The checkerboard
 * shows while waiting (with the file icon for a files card) and behind transparent images, like
 * the shelf.
 */
const ImageCard: FC<ClipboardItem> = (props) => {
  const { fileEntries, height, imageThumbnailPath, width } = props;
  const { clipboard } = useSnapshot(settingsState);

  const maxHeight = clipboard.display.imageMaxHeight;
  const size = thumbnailSize(width, height, maxHeight);
  const style: CSSProperties = {
    height: size.height,
    width: size.width ?? (imageThumbnailPath ? void 0 : maxHeight),
  };

  return (
    <div
      className="shelf-checker flex min-w-1 max-w-full items-center justify-center self-start overflow-hidden"
      style={style}
    >
      {imageThumbnailPath ? (
        <AssetImage
          alt=""
          className="h-full w-auto max-w-full object-contain"
          src={imageThumbnailPath}
        />
      ) : (
        <AssetImage
          alt=""
          className="size-8 max-h-full max-w-full"
          src={fileEntries?.[0]?.iconPath}
        />
      )}
    </div>
  );
};

/**
 * The size a thumbnail is shown at: scaled to fit `THUMBNAIL_MAX_SIDE` as Rust makes it, then
 * capped at the max height; never 0 for a sliver-thin image (Rust keeps at least 1 px a side).
 * Unknown dimensions give only the max height.
 */
const thumbnailSize = (
  width: number | null,
  height: number | null,
  maxHeight: number,
) => {
  if (!width || !height) {
    return { height: maxHeight, width: void 0 };
  }

  const scale = THUMBNAIL_MAX_SIDE / Math.max(width, height);
  const boxHeight = Math.max(
    1,
    Math.min(maxHeight, Math.round(height * scale)),
  );

  return {
    height: boxHeight,
    width: Math.max(1, Math.round((boxHeight * width) / height)),
  };
};

export default ImageCard;
