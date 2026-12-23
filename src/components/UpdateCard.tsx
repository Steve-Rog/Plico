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
import { cn } from "@/utils/cn";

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

interface UpdateCardProps {
  /** Corners and padding, when they must match the blocks around the card. */
  className?: string;
  /** Starts the install; the default reports a failure in a toast of this window. */
  onInstall?: () => Promise<void>;
}

/**
 * Card shown only while the daily check has found a newer release: version, "Update and
 * restart" (Rust downloads, verifies, installs and restarts Plico) and a link to the release page.
 * While an install runs it shows the download progress instead. Only the title is a live region:
 * the progress text would be read out at every step.
 */
const UpdateCard: FC<UpdateCardProps> = (props) => {
  const {
    className = "rounded-2 px-2.5 py-2",
    onInstall = installAvailableUpdate,
  } = props;
  const { t } = useTranslation("preferences");
  const update = useAvailableUpdate();
  const progress = useUpdateProgress();
  const [starting, setStarting] = useState(false);

  const install = async () => {
    setStarting(true);

    try {
      await onInstall();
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
    <div
      className={cn(
        "border border-ant-primary-border bg-ant-primary-bg",
        className,
      )}
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <i
          aria-hidden="true"
          className="i-lucide:circle-arrow-down shrink-0 text-ant-primary text-base"
        />
        <div
          className="min-w-0 flex-1 font-medium text-ant-text text-xs leading-tight"
          role="status"
        >
          {t("update.title", { version: update.version })}
        </div>
      </div>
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
        <div className="mt-1.5 flex flex-wrap items-center gap-1">
          <Button onClick={install} size="small" type="primary">
            {t("update.install")}
          </Button>
          <Button onClick={openReleaseNotes} size="small" type="link">
            {t("update.releaseNotes")}
          </Button>
        </div>
      )}
    </div>
  );
};

export default UpdateCard;
