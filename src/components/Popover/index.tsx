import { Popover as AntdPopover, type PopoverProps } from "antd";
import type { FC } from "react";
import { useState } from "react";
import Tooltip, {
  type OverlayTooltipConfig,
  resolveOverlayTooltipProps,
} from "@/components/Tooltip";

export interface AppPopoverProps extends PopoverProps {
  tooltip?: OverlayTooltipConfig | false;
}

/**
 * Wraps the trigger in a Tooltip and closes the Tooltip while the Popover is open.
 */
const renderPopoverTrigger = (
  children: PopoverProps["children"],
  tooltip: OverlayTooltipConfig | false | undefined,
  open: boolean,
): PopoverProps["children"] => {
  if (tooltip === false || tooltip === null || tooltip === void 0) {
    return children;
  }

  const tooltipProps = resolveOverlayTooltipProps(tooltip);

  return (
    <Tooltip {...tooltipProps} open={open ? false : tooltipProps.open}>
      {children}
    </Tooltip>
  );
};

/**
 * Shared wrapper of antd Popover: turns on `align.overflow.shiftX/Y` by default,
 * so near an edge the overlay slides along the axis to stay inside the window (the arrow stays
 * on the trigger center).
 * Fully compatible with the native Popover; a passed `align` replaces the default entirely.
 */
const Popover: FC<AppPopoverProps> = (props) => {
  const { align, children, onOpenChange, open, tooltip, ...rest } = props;
  const [innerOpen, setInnerOpen] = useState(false);
  const mergedOpen = open ?? innerOpen;

  const handleOpenChange: NonNullable<PopoverProps["onOpenChange"]> = (
    nextOpen,
  ) => {
    setInnerOpen(nextOpen);
    onOpenChange?.(nextOpen);
  };

  return (
    <AntdPopover
      align={
        align ?? { overflow: { adjustY: true, shiftX: true, shiftY: true } }
      }
      onOpenChange={handleOpenChange}
      open={open}
      {...rest}
    >
      {renderPopoverTrigger(children, tooltip, mergedOpen)}
    </AntdPopover>
  );
};

export default Popover;
