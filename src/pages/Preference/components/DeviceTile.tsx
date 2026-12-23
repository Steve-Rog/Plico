import type { FC } from "react";
import { cn } from "@/utils/cn";

/** The picture of a device; `active` lights it up with a green dot, like a presence badge. */
export const DeviceTile: FC<{
  active: boolean;
  /** UnoCSS icon class. */
  icon: string;
}> = (props) => {
  const { active, icon } = props;

  return (
    <span
      aria-hidden="true"
      className={cn(
        "relative flex size-11 shrink-0 items-center justify-center rounded-2.5 transition-colors motion-reduce:transition-none",
        {
          "bg-ant-fill-tertiary text-ant-tertiary": !active,
          "bg-ant-primary-bg text-ant-primary": active,
        },
      )}
    >
      <i className={cn(icon, "text-xl")} />
      {active ? (
        <span className="absolute -right-0.5 -bottom-0.5 size-3 rounded-full border-2 border-ant-container bg-ant-success" />
      ) : null}
    </span>
  );
};
