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
      <div className="rounded-2 border border-ant-border-secondary bg-ant-fill-quaternary px-2.5 py-2 text-xs leading-tight">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
          <i
            aria-hidden="true"
            className={cn("i-lucide:hard-drive shrink-0 text-base", {
              "text-ant-error": isError || level === "veryLarge",
              "text-ant-primary": !isError && level === "normal",
              "text-ant-warning": !isError && level === "large",
            })}
          />
          <span className="font-medium text-ant-text">
            {t("storage.title")}
          </span>
          <span
            className={cn("ml-auto", {
              "text-ant-error": isError,
              "text-ant-secondary": !isError,
            })}
          >
            {sizeLabel}
          </span>
        </div>
        {level !== "normal" && (
          <div className="mt-1 text-ant-secondary">{t(`storage.${level}`)}</div>
        )}
      </div>
    </div>
  );
};

export default PreferenceStorageUsagePanel;
