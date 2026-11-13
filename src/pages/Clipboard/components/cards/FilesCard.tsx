import type { FC } from "react";
import { useSnapshot } from "valtio";
import AssetImage from "@/components/AssetImage";
import Highlight from "@/components/Highlight";
import { clipboardViewState } from "@/stores/clipboardView";
import type { ClipboardItem, FileEntry } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import ImageCard from "./ImageCard";

/**
 * Files card: `fileEntries` and `filesPreviewKind` are prepared by the Rust commands,
 * the frontend only branches on the kind: `imagePreview` shows the thumbnail of the one image
 * file (`imageThumbnailPath`), `list` the file list; entries whose path is gone
 * (`exists = false`) always use list, with the name struck out.
 */
const FilesCard: FC<ClipboardItem> = (props) => {
  const entries = props.fileEntries ?? [];
  const { keyword } = useSnapshot(clipboardViewState);

  if (props.filesPreviewKind === "imagePreview") {
    return <ImageCard {...props} />;
  }

  return (
    <div className="flex flex-col gap-1">
      {entries.map((entry) => {
        return <FileRow entry={entry} key={entry.path} keyword={keyword} />;
      })}
    </div>
  );
};

interface FileRowProps {
  entry: FileEntry;
  keyword: string;
}

const FileRow: FC<FileRowProps> = (props) => {
  const { entry, keyword } = props;

  return (
    <div className="flex items-center gap-1 truncate" title={entry.path}>
      <AssetImage className="size-5" src={entry.iconPath} />

      <Highlight
        className={cn("truncate", { "line-through": !entry.exists })}
        keyword={keyword}
        text={entry.name}
      />
    </div>
  );
};

export default FilesCard;
