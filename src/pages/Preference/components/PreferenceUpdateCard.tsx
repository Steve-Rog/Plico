import { Button } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { openAvailableUpdate } from "@/commands";
import { useAvailableUpdate } from "@/hooks/useAvailableUpdate";

/**
 * Sidebar card shown only while the daily check has found a newer release: version, short
 * notes and a button that opens the release page (Rust picks the URL).
 */
const PreferenceUpdateCard: FC = () => {
  const { t } = useTranslation("preferences");
  const update = useAvailableUpdate();

  const download = async () => {
    try {
      await openAvailableUpdate();
    } catch {
      // `call` already reported the reason.
    }
  };

  if (!update) return null;

  return (
    <div className="px-3 pb-2">
      <div
        className="flex min-w-0 items-start gap-2.5 rounded-2 border border-ant-primary-border bg-ant-primary-bg px-3 py-3"
        role="status"
      >
        <span className="flex size-7 shrink-0 items-center justify-center text-ant-primary text-lg">
          <i aria-hidden="true" className="i-lucide:circle-arrow-down" />
        </span>
        <div className="min-w-0 flex-1">
          <div className="font-medium text-ant-text text-sm leading-tight">
            {t("update.title", { version: update.version })}
          </div>
          {update.notes && (
            <div
              className="mt-1 line-clamp-3 break-words text-ant-secondary text-xs leading-tight"
              title={update.notes}
            >
              {update.notes}
            </div>
          )}
          <Button
            className="mt-2"
            onClick={download}
            size="small"
            type="primary"
          >
            {t("update.download")}
          </Button>
        </div>
      </div>
    </div>
  );
};

export default PreferenceUpdateCard;
