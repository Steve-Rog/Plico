import type { FC } from "react";

interface LinkQrCodeProps {
  svg: string;
}

/**
 * The QR code of a link, drawn by Rust on this computer. Always black on white: phones read that
 * best, in the dark theme too.
 */
const LinkQrCode: FC<LinkQrCodeProps> = (props) => {
  const { svg } = props;

  return (
    <div className="flex size-full items-center justify-center">
      <img
        alt=""
        className="size-33 rounded-2"
        draggable={false}
        src={`data:image/svg+xml,${encodeURIComponent(svg)}`}
      />
    </div>
  );
};

export default LinkQrCode;
