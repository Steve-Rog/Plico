import { QRCode } from "antd";
import type { FC } from "react";

interface LinkQrCodeProps {
  value: string;
}

/**
 * The QR code of a link, drawn on this computer. Always black on white: phones read that best,
 * in the dark theme too.
 */
const LinkQrCode: FC<LinkQrCodeProps> = (props) => {
  const { value } = props;

  return (
    <div className="flex size-full items-center justify-center">
      <QRCode
        bgColor="#ffffff"
        bordered={false}
        color="#000000"
        errorLevel="L"
        marginSize={2}
        size={132}
        type="svg"
        value={value}
      />
    </div>
  );
};

export default LinkQrCode;
