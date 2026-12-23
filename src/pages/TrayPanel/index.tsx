import { useEventListener, useMount, useUnmount } from "ahooks";
import { Button, Dropdown, type MenuProps } from "antd";
import { type FC, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import {
  type CapturePause,
  getCapturePause,
  getPasteStackStatus,
  type PauseLength,
  runTrayAction,
  setCapturePause,
  setTrayPanelHeight,
  type TrayAction,
  togglePasteStack,
  updateSettings,
} from "@/commands";
import UpdateCard from "@/components/UpdateCard";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriSnapshot } from "@/hooks/useTauriSnapshot";
import { settingsState } from "@/stores/settings";
import { cn } from "@/utils/cn";
import { isWin } from "@/utils/is";
import AutoSendTile from "./components/AutoSendTile";
import PanelRow from "./components/PanelRow";
import QuickTile from "./components/QuickTile";

const PAUSE_LENGTHS: PauseLength[] = [
  "quarterHour",
  "hour",
  "tomorrow",
  "untilResumed",
];

/**
 * Shows when a timed pause ends, with the day when it is not today.
 */
const formatPauseEnd = (until: string, locale: string) => {
  const end = new Date(until);
  const today = end.toDateString() === new Date().toDateString();

  return new Intl.DateTimeFormat(locale, {
    hour: "2-digit",
    minute: "2-digit",
    weekday: today ? void 0 : "long",
  }).format(end);
};

/**
 * The panel under the tray icon: capture pause, the update card, quick switches and the way in.
 * Rust owns the window; the page tells it how tall its content is.
 */
const TrayPanel: FC = () => {
  const { t, i18n } = useTranslation("clipboard");
  const settings = useSnapshot(settingsState);
  const [pause, setPause] = useState<CapturePause>();
  const [stackActive, setStackActive] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const observerRef = useRef<ResizeObserver>(void 0);

  const { copySound } = settings.clipboard.feedback;
  const { pastePlain } = settings.clipboard.content;
  const { openClipboard, openPreference } = settings.shortcuts;
  const paused = pause?.paused ?? false;

  useTauriSnapshot(TAURI_EVENT.CLIPBOARD_PAUSE, getCapturePause, setPause);
  useTauriSnapshot(
    TAURI_EVENT.PASTE_STACK_UPDATED,
    getPasteStackStatus,
    (status) => {
      setStackActive(status.active);
    },
  );

  useMount(() => {
    const panel = panelRef.current;
    const content = contentRef.current;
    if (!panel || !content) return;

    observerRef.current = new ResizeObserver(() => {
      const borders = panel.offsetHeight - panel.clientHeight;
      const { height } = content.getBoundingClientRect();

      void setTrayPanelHeight(Math.ceil(height) + borders);
    });
    observerRef.current.observe(content);
  });

  useUnmount(() => {
    observerRef.current?.disconnect();
  });

  /** Runs a command whose failure `call` already reported. */
  const run = async (command: () => Promise<unknown>) => {
    try {
      await command();
    } catch {
      // `call` already reported the reason.
    }
  };

  const runAction = (action: TrayAction) => {
    void run(() => {
      return runTrayAction(action);
    });
  };

  useEventListener("keydown", (event) => {
    // An open menu closes first.
    if (event.key !== "Escape" || event.defaultPrevented) return;

    runAction("close");
  });

  const installUpdate = () => {
    return runTrayAction("installUpdate");
  };

  const changePause = (length: PauseLength | null) => {
    void run(() => {
      return setCapturePause(length);
    });
  };

  const toggleStack = () => {
    void run(togglePasteStack);
  };

  const togglePastePlain = () => {
    void run(() => {
      return updateSettings({
        clipboard: { content: { pastePlain: !pastePlain } },
      });
    });
  };

  const toggleCopySound = () => {
    void run(() => {
      return updateSettings({
        clipboard: { feedback: { copySound: !copySound } },
      });
    });
  };

  const chooseMore: MenuProps["onClick"] = ({ key }) => {
    runAction(key as TrayAction);
  };

  const moreItems: MenuProps["items"] = [
    ...(settings.general.checkUpdates
      ? [
          { key: "checkUpdate", label: t("trayPanel.checkUpdate") },
          { type: "divider" as const },
        ]
      : []),
    { key: "website", label: t("trayPanel.website") },
    { key: "sourceCode", label: t("trayPanel.sourceCode") },
    { type: "divider" },
    { key: "relaunch", label: t("trayPanel.relaunch") },
  ];

  let statusText = t("trayPanel.recording");
  if (pause?.paused) {
    statusText = pause.until
      ? t("trayPanel.pausedUntil", {
          time: formatPauseEnd(pause.until, i18n.language),
        })
      : t("trayPanel.paused");
  }

  return (
    <div
      className={cn("floating-panel tray-panel h-screen overflow-y-auto", {
        "rounded-3.5": !isWin,
        "tray-panel-flush rounded-2": isWin,
      })}
      ref={panelRef}
    >
      <div className="flex flex-col gap-2 p-2.5" ref={contentRef}>
        <section
          aria-label={t("trayPanel.pause")}
          className="tray-module flex flex-col gap-3 p-3"
        >
          <header className="flex items-center gap-3">
            <img
              alt=""
              className={cn(
                "size-10 shrink-0 transition motion-reduce:transition-none",
                { "opacity-50 grayscale": paused },
              )}
              draggable={false}
              src="/logo.png"
            />
            <div className="min-w-0 flex-1">
              <div className="font-semibold text-base leading-tight">Plico</div>
              <div
                className="mt-0.5 flex min-w-0 items-center gap-1.5 text-ant-secondary text-xs"
                role="status"
              >
                <span
                  aria-hidden="true"
                  className={cn("size-2 shrink-0 rounded-full", {
                    "bg-ant-success": !paused,
                    "bg-ant-warning": paused,
                  })}
                />
                <span className="truncate">{statusText}</span>
              </div>
            </div>
            <Dropdown
              menu={{ items: moreItems, onClick: chooseMore }}
              trigger={["click"]}
            >
              <Button
                aria-label={t("trayPanel.more")}
                className="self-start"
                icon={
                  <i aria-hidden="true" className="i-lucide:ellipsis size-4" />
                }
                shape="circle"
                size="small"
                type="text"
              />
            </Dropdown>
          </header>

          {paused ? (
            <Button
              block
              icon={<i aria-hidden="true" className="i-lucide:play size-4" />}
              onClick={() => {
                changePause(null);
              }}
              shape="round"
              type="primary"
            >
              {t("trayPanel.resume")}
            </Button>
          ) : (
            <div className="flex h-8 items-center rounded-full bg-ant-fill-tertiary p-0.5">
              <span
                aria-hidden="true"
                className="mr-1 ml-3 shrink-0 text-ant-secondary text-xs"
              >
                {t("trayPanel.pause")}
              </span>
              {PAUSE_LENGTHS.map((length) => {
                const label = t(`trayPanel.${length}`);
                const endless = length === "untilResumed";

                return (
                  <button
                    aria-label={t("trayPanel.pauseFor", { length: label })}
                    className="flex h-full flex-1 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent px-1 text-ant-text text-xs transition-colors hover:bg-ant-primary hover:text-ant-light-solid motion-reduce:transition-none"
                    key={length}
                    onClick={() => {
                      changePause(length);
                    }}
                    title={t("trayPanel.pauseFor", { length: label })}
                    type="button"
                  >
                    {endless ? (
                      <i
                        aria-hidden="true"
                        className="i-lucide:infinity size-4"
                      />
                    ) : (
                      label
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </section>

        <div className="empty:hidden">
          <UpdateCard className="rounded-2.75 p-3" onInstall={installUpdate} />
        </div>

        <div className="grid grid-cols-2 gap-2">
          <QuickTile
            active={stackActive}
            icon="i-lucide:layers"
            label={t("trayPanel.pasteStack")}
            onClick={toggleStack}
          />
          <AutoSendTile />
          <QuickTile
            active={pastePlain}
            icon="i-lucide:remove-formatting"
            label={t("trayPanel.pastePlain")}
            onClick={togglePastePlain}
          />
          <QuickTile
            active={copySound}
            icon={copySound ? "i-lucide:volume-2" : "i-lucide:volume-x"}
            label={t("trayPanel.copySound")}
            onClick={toggleCopySound}
          />
        </div>

        <nav className="tray-module p-1">
          <PanelRow
            icon="i-lucide:panel-bottom"
            label={t("trayPanel.openShelf")}
            onClick={() => {
              runAction("openShelf");
            }}
            shortcut={openClipboard}
          />
          <PanelRow
            icon="i-lucide:settings"
            label={t("trayPanel.preferences")}
            onClick={() => {
              runAction("openPreferences");
            }}
            shortcut={openPreference}
          />
          <PanelRow
            icon="i-lucide:power"
            label={t("trayPanel.quit")}
            onClick={() => {
              runAction("quit");
            }}
          />
        </nav>
      </div>
    </div>
  );
};

export default TrayPanel;
