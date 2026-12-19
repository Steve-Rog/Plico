import type { FC } from "react";
import { cn } from "@/utils/cn";

interface DeviceIconProps {
  className?: string;
  /** Where the card comes from, e.g. "From PC-Studio": accessible name and tooltip. */
  label: string;
}

/**
 * Takes the place of the source app icon on a card received from another device. Plico does not
 * know whether that is a Mac or a PC, so one icon stands for both.
 */
const DeviceIcon: FC<DeviceIconProps> = (props) => {
  const { className, label } = props;

  return (
    <span
      aria-label={label}
      className={cn(
        "flex items-center justify-center text-ant-secondary",
        className,
      )}
      // Found by the shelf's arrival motion (`useReceivedGlow`), which pops the icon.
      data-device-icon=""
      role="img"
      title={label}
    >
      <i aria-hidden="true" className="i-lucide:monitor-smartphone size-full" />
    </span>
  );
};

export default DeviceIcon;
