import type { CSSProperties, FC } from "react";
import { useSnapshot } from "valtio";
import AssetImage from "@/components/AssetImage";
import { settingsState } from "@/stores/settings";
import type { ClipboardItem } from "@/types/clipboard";

/**
 * Image card: gets the thumbnail path from Rust by `content` (file name) and loads it with
 * `convertFileSrc`.
 * The height is capped by the setting; width/height come from the DB, no size label when
 * missing.
 */
const ImageCard: FC<ClipboardItem> = (props) => {
  const { imageThumbnailPath } = props;
  const { clipboard } = useSnapshot(settingsState);
  const style: CSSProperties = {
    maxHeight: clipboard.display.imageMaxHeight,
  };

  return (
    <AssetImage className="self-start" src={imageThumbnailPath} style={style} />
  );
};

export default ImageCard;
