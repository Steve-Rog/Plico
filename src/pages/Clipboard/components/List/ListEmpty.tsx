import { Empty } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { ClipboardRange, ClipboardTypeFilter } from "@/types/clipboard";
import { getEmptyDescription } from "../../lib/emptyDescription";

interface ListEmptyProps {
  category: ClipboardTypeFilter | null;
  groupId: string | null;
  groupName: string | null;
  keyword: string;
  range: ClipboardRange;
}

/**
 * The empty list, with a text that names the search and filters that left it empty.
 */
const ListEmpty: FC<ListEmptyProps> = (props) => {
  const { category, groupId, groupName, keyword, range } = props;
  const { t } = useTranslation("clipboard");

  const description = getEmptyDescription(
    t,
    keyword,
    range,
    category,
    groupId,
    groupName,
  );

  return (
    <div
      className="flex flex-1 flex-col items-center justify-center"
      data-tauri-drag-region
    >
      <Empty description={description} image={Empty.PRESENTED_IMAGE_SIMPLE} />
    </div>
  );
};

export default ListEmpty;
