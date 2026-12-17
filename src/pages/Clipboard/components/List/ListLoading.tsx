import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/utils/cn";
import ListPlaceholder from "./ListPlaceholder";

/** Stand-in cards shown before the first page arrives: more than fit on a wide screen. */
const LOADING_PLACEHOLDERS = [0, 1, 2, 3, 4, 5, 6, 7];

interface ListLoadingProps {
  isShelf: boolean;
}

/**
 * The list before its first page: stand-ins the size of the cards about to arrive, so nothing
 * jumps when they do.
 */
const ListLoading: FC<ListLoadingProps> = (props) => {
  const { isShelf } = props;
  const { t } = useTranslation("clipboard");

  return (
    <div
      aria-busy="true"
      aria-label={t("shelf.loading")}
      className={cn("flex flex-1 overflow-hidden", {
        "flex-col": !isShelf,
      })}
      role="status"
    >
      {LOADING_PLACEHOLDERS.map((index) => {
        return <ListPlaceholder index={index} isShelf={isShelf} key={index} />;
      })}
    </div>
  );
};

export default ListLoading;
