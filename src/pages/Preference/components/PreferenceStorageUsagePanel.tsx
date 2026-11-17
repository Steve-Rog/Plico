import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { StorageUsage } from "@/commands";
import { cn } from "@/utils/cn";
import { formatBytes } from "@/utils/format";
import type { PreferenceStorageState } from "../types/preferences";
import { storageLevel } from "../utils/storageUsage";

interface PreferenceStorageUsagePanelProps {
  state: PreferenceStorageState;
  storageUsage: StorageUsage | null;
}

/**
 * Local storage summary in the sidebar: the recursive size of the current environment's data
 * folder. Above 1 GB (2 GB) the icon turns yellow (red) with a short note.
 */
const PreferenceStorageUsagePanel: FC<PreferenceStorageUsagePanelProps> = (
  props,
) => {
  const { t, i18n } = useTranslation("preferences");
  const { state, storageUsage } = props;
  const level =
    state === "ready" && storageUsage
      ? storageLevel(storageUsage.totalBytes)
      : "normal";
  const isError = state === "error";

  const sizeLabel = isError
    ? t("storage.error")
    : storageUsage
      ? formatBytes(storageUsage.totalBytes, i18n.language)
      : t("storage.loading");

  return (
    <div className="px-3 pb-3">
      <div className="flex min-w-0 items-start gap-2.5 rounded-2 border border-ant-border-secondary bg-ant-fill-quaternary px-3 py-3">
        <span
          className={cn(
            "flex size-7 shrink-0 items-center justify-center text-lg",
            {
              "text-ant-error": isError || level === "veryLarge",
              "text-ant-primary": !isError && level === "normal",
              "text-ant-warning": !isError && level === "large",
            },
          )}
        >
          <i aria-hidden="true" className="i-lucide:hard-drive" />
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate font-medium text-ant-text text-sm leading-tight">
            {t("storage.title")}
          </div>
          <div
            className={cn("mt-1 truncate font-medium text-xs leading-tight", {
              "text-ant-error": isError,
              "text-ant-secondary": !isError,
            })}
          >
            {sizeLabel}
          </div>
          {level !== "normal" && (
            <div className="mt-1 text-ant-secondary text-xs leading-tight">
              {t(`storage.${level}`)}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

export default PreferenceStorageUsagePanel;
