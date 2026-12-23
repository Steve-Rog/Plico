import type { FC } from "react";
import { cn } from "@/utils/cn";

interface KeycapsProps {
  className?: string;
  /** The key labels of the current platform, in press order. */
  keys: readonly string[];
  /** The user can change these keys: they take the accent color. */
  editable?: boolean;
  large?: boolean;
  /** A "/" stands between alternative keys instead of being a key. */
  alternatives?: boolean;
}

/**
 * A shortcut drawn as the keys to press.
 */
const Keycaps: FC<KeycapsProps> = (props) => {
  const {
    className,
    keys,
    editable = false,
    large = false,
    alternatives = false,
  } = props;

  return (
    <span className={cn("inline-flex items-center gap-1", className)}>
      {keys.map((key, index) => {
        if (alternatives && key === "/") {
          return (
            <span
              className="text-ant-tertiary text-xs"
              // biome-ignore lint/suspicious/noArrayIndexKey: the keys never reorder
              key={index}
            >
              /
            </span>
          );
        }

        return (
          <kbd
            className={cn(
              "inline-flex items-center justify-center rounded-1.5 border border-b-2 font-medium font-sans leading-none",
              {
                "border-ant-border bg-ant-fill-quaternary text-ant-secondary":
                  !editable,
                "border-ant-primary/45 bg-ant-primary-bg text-ant-primary":
                  editable,
                "h-6.5 min-w-6.5 px-1.5 text-xs": !large,
                "h-8 min-w-8 px-2 text-sm": large,
              },
            )}
            // biome-ignore lint/suspicious/noArrayIndexKey: the keys never reorder
            key={index}
          >
            {key}
          </kbd>
        );
      })}
    </span>
  );
};

export default Keycaps;
