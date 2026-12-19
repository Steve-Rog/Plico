import { theme } from "antd";
import { type FC, useMemo } from "react";
import { useTranslation } from "react-i18next";
import Highlight from "@/components/Highlight";
import { cssColorToRgba, hexToRgb, swatchTextColor } from "@/utils/color";
import { nearestColorName } from "../../lib/colorName";

interface ShelfColorBodyProps {
  color: string;
  keyword: string;
}

/**
 * Shows a full color swatch with a named solid value or the original gradient label.
 */
const ShelfColorBody: FC<ShelfColorBodyProps> = (props) => {
  const { color, keyword } = props;
  const { t } = useTranslation("clipboard");
  const { token } = theme.useToken();
  const rgba = useMemo(() => {
    return cssColorToRgba(color);
  }, [color]);

  if (!rgba) {
    return (
      <div
        className="flex size-full items-end p-3"
        style={{ background: color }}
      >
        <span
          className="min-w-0 truncate rounded-1.5 bg-ant-container px-1.5 py-0.5 font-mono text-ant-text text-xs"
          title={color}
        >
          <Highlight keyword={keyword} text={color} />
        </span>
      </div>
    );
  }

  const [r, g, b, alpha] = rgba;
  const name = nearestColorName(r, g, b);
  const hex = [r, g, b]
    .map((channel) => {
      return channel.toString(16).padStart(2, "0").toUpperCase();
    })
    .join("");
  const opacity = alpha < 1 ? ` · ${Math.round(alpha * 100)} %` : "";
  const value = `#${hex} · rgb(${r} ${g} ${b})${opacity}`;

  return (
    <div className="size-full bg-ant-container">
      <div
        className="flex size-full flex-col justify-end p-3"
        style={{
          backgroundColor: color,
          color: swatchTextColor(rgba, hexToRgb(token.colorBgContainer)),
        }}
      >
        <span className="truncate font-semibold text-2xl leading-8">
          {t(`colorNames.${name}`)}
        </span>
        <span className="truncate font-mono text-xs">
          <Highlight keyword={keyword} text={value} />
        </span>
      </div>
    </div>
  );
};

export default ShelfColorBody;
