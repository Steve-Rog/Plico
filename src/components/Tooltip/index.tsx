import { Tooltip as AntdTooltip, type TooltipProps } from "antd";
import type { FC } from "react";
import { isValidElement } from "react";

export type OverlayTooltipConfig =
  | TooltipProps["title"]
  | Omit<TooltipProps, "children">;

/**
 * Whether the overlay wrapper got a Tooltip config object or content to use as title directly.
 */
export const isOverlayTooltipProps = (
  tooltip: OverlayTooltipConfig,
): tooltip is Omit<TooltipProps, "children"> => {
  if (tooltip === null) return false;
  if (Array.isArray(tooltip)) return false;
  if (isValidElement(tooltip)) return false;

  return typeof tooltip === "object";
};

/**
 * Turns the overlay wrapper's tooltip shorthand into antd Tooltip props.
 */
export const resolveOverlayTooltipProps = (
  tooltip: OverlayTooltipConfig,
): Omit<TooltipProps, "children"> => {
  if (isOverlayTooltipProps(tooltip)) return tooltip;

  return { title: tooltip };
};

/**
 * Shared wrapper of antd Tooltip: turns on `align.overflow.shiftX/Y` by default,
 * so near an edge the overlay slides along the axis to stay inside the window (the arrow stays
 * on the trigger center).
 * Fully compatible with the native Tooltip; a passed `align` replaces the default entirely.
 */
const Tooltip: FC<TooltipProps> = (props) => {
  const { align, ...rest } = props;

  return (
    <AntdTooltip
      align={
        align ?? { overflow: { adjustY: true, shiftX: true, shiftY: true } }
      }
      {...rest}
    />
  );
};

export default Tooltip;
