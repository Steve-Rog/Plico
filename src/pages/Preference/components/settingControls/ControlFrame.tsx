import type { FC, ReactNode } from "react";

interface ControlFrameProps {
  children: ReactNode;
}

/**
 * Passes the right-hand control through; controls keep antd's default style.
 */
const ControlFrame: FC<ControlFrameProps> = (props) => {
  const { children } = props;

  return <>{children}</>;
};

export default ControlFrame;
