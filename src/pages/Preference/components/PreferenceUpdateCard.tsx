import { Button, Progress } from "antd";
import { type FC, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  installAvailableUpdate,
  openAvailableUpdate,
  type UpdateProgress,
} from "@/commands";
import {
  useAvailableUpdate,
  useUpdateProgress,
} from "@/hooks/useAvailableUpdate";

/**
 * Percent downloaded, or `null` when the server sent no size.
 */
const percentOf = (progress: UpdateProgress) => {
  if (!progress.total) return null;

  return Math.min(
    100,
    Math.floor((progress.downloaded / progress.total) * 100),
  );
};

/**
 * Sidebar card shown only while the daily check has found a newer release: version, short
 * notes, "Update and restart" (Rust downloads, verifies, installs and restarts Plico) and a
 * link to the release page. While an install runs it shows the download progress instead.
 * Only the title is a live region: the progress text would be read out at every step.
 */
const PreferenceUpdateCard: FC = () => {
  const { t } = useTranslation("preferences");
  const update = useAvailableUpdate();
  const progress = useUpdateProgress();
  const [starting, setStarting] = useState(false);

  const install = async () => {
    setStarting(true);

    try {
      await installAvailableUpdate();
    } catch {
      // `call` already reported the reason.
    } finally {
      setStarting(false);
    }
  };

  const openReleaseNotes = async () => {
    try {
      await openAvailableUpdate();
    } catch {
      // `call` already reported the reason.
    }
  };

  if (!update) return null;

  const busy = starting || progress !== null;
  const percent = progress ? percentOf(progress) : null;
  let statusText = t("update.downloading", { percent });
  if (progress?.installing) {
    statusText = t("update.installing");
  } else if (percent === null) {
    statusText = t("update.downloadingUnknown");
  }

  return (
    <div className="px-3 pb-2">
      <div className="flex min-w-0 items-start gap-2.5 rounded-2 border border-ant-primary-border bg-ant-primary-bg px-3 py-3">
        <span className="flex size-7 shrink-0 items-center justify-center text-ant-primary text-lg">
          <i aria-hidden="true" className="i-lucide:circle-arrow-down" />
        </span>
        <div className="min-w-0 flex-1">
          <div
            className="font-medium text-ant-text text-sm leading-tight"
            role="status"
          >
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
          {busy ? (
            <div className="mt-2">
              <Progress
                percent={progress?.installing ? 100 : (percent ?? 0)}
                showInfo={false}
                size="small"
                status="active"
              />
              {/* Not a live region: it changes with every progress step. */}
              <div aria-live="off" className="text-ant-secondary text-xs">
                {statusText}
              </div>
            </div>
          ) : (
            <div className="mt-2 flex flex-wrap items-center gap-1">
              <Button onClick={install} size="small" type="primary">
                {t("update.install")}
              </Button>
              <Button onClick={openReleaseNotes} size="small" type="link">
                {t("update.releaseNotes")}
              </Button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

export default PreferenceUpdateCard;
