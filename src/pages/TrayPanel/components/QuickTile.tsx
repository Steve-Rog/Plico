import type { ButtonHTMLAttributes, FC } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/utils/cn";

interface QuickTileProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  active: boolean;
  /** UnoCSS icon class. */
  icon: string;
  label: string;
  /** The line under the label; the default says on or off. */
  hint?: string;
}

/**
 * A switch of the tray panel drawn as a tile whose round icon lights up; `...rest` lets a dropdown
 * open from it.
 */
const QuickTile: FC<QuickTileProps> = (props) => {
  const { active, icon, label, hint, className, ...rest } = props;
  const { t } = useTranslation("clipboard");

  return (
    <button
      {...rest}
      aria-pressed={active}
      className={cn(
        "tray-module tray-module-button flex min-w-0 cursor-pointer flex-col items-start gap-2 p-3 text-left text-ant-text",
        className,
      )}
      type="button"
    >
      <span
        aria-hidden="true"
        className={cn(
          "flex size-8 items-center justify-center rounded-full transition-colors motion-reduce:transition-none",
          {
            "bg-ant-fill-secondary text-ant-secondary": !active,
            "bg-ant-primary text-ant-light-solid": active,
          },
        )}
      >
        <i className={cn(icon, "size-4")} />
      </span>
      <span className="flex w-full min-w-0 flex-col gap-0.5">
        <span className="truncate font-medium text-sm leading-tight">
          {label}
        </span>
        <span
          className={cn("truncate text-xs leading-tight", {
            "text-ant-primary": active,
            "text-ant-secondary": !active,
          })}
        >
          {hint ?? t(active ? "trayPanel.on" : "trayPanel.off")}
        </span>
      </span>
    </button>
  );
};

export default QuickTile;
