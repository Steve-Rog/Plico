import type { FC } from "react";
import { useTranslation } from "react-i18next";
import ListPlaceholder from "./ListPlaceholder";

/** Stand-in cards shown before the first page arrives: more than fit on a wide screen. */
const LOADING_PLACEHOLDERS = [0, 1, 2, 3, 4, 5, 6, 7];

/**
 * The list before its first page: stand-ins the size of the cards about to arrive, so nothing
 * jumps when they do.
 */
const ListLoading: FC = () => {
  const { t } = useTranslation("clipboard");

  return (
    <div
      aria-busy="true"
      aria-label={t("shelf.loading")}
      className="flex flex-1 overflow-hidden"
      role="status"
    >
      {LOADING_PLACEHOLDERS.map((index) => {
        return <ListPlaceholder index={index} key={index} />;
      })}
    </div>
  );
};

export default ListLoading;
