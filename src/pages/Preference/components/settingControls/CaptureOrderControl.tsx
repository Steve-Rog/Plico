import type { TreeDataNode } from "antd";
import { Button } from "antd";
import type { TFunction } from "i18next";
import type { FC } from "react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import Tooltip from "@/components/Tooltip";
import {
  CAPTURE_KIND_ORDER,
  isCaptureKind,
  resolveCaptureKindIcon,
  translateCaptureKindLabel,
} from "@/constants/captureKinds";
import type { CaptureKind } from "@/types/settings";
import { cn } from "@/utils/cn";
import type { PreferenceSetting, SettingValue } from "../../types/preferences";
import {
  translatePreferenceControlLabel,
  translatePreferenceSetting,
} from "../../utils/preferenceI18n";
import SortableTreeModal from "./SortableTreeModal";
import type { ControlProps } from "./types";

interface CaptureOrderControlProps extends ControlProps {
  setting: PreferenceSetting;
  value?: SettingValue;
}

/**
 * Sets the capture priority of multi-format clipboard content in a draggable Tree dialog.
 */
const CaptureOrderControl: FC<CaptureOrderControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { t: commonT } = useTranslation("common");
  const { disabled, onChange, setting, value } = props;
  const captureOrder = resolveCaptureOrder(value);
  const selectedLabels = resolveCaptureOrderLabels(t, captureOrder);
  const controlLabel = translatePreferenceControlLabel(t, setting);
  const [open, setOpen] = useState(false);
  const [treeData, setTreeData] = useState<TreeDataNode[]>([]);

  if (setting.control.type !== "sortableTree") return null;

  const openModal = () => {
    setTreeData(buildTreeData(t, setting, captureOrder));
    setOpen(true);
  };

  const closeModal = () => {
    setOpen(false);
  };

  const handleSave = async (nextOrder: string[]) => {
    await onChange(setting, resolveCaptureOrder(nextOrder));
    setOpen(false);
  };

  return (
    <>
      <Tooltip title={selectedLabels}>
        <Button disabled={disabled} onClick={openModal}>
          {controlLabel}
        </Button>
      </Tooltip>

      <SortableTreeModal
        cancelText={commonT("actions.cancel")}
        okText={commonT("actions.save")}
        onCancel={closeModal}
        onSave={handleSave}
        open={open}
        title={translatePreferenceSetting(t, setting, "title")}
        treeData={treeData}
      />
    </>
  );
};

export default CaptureOrderControl;

/**
 * Parses the capture order value, adding missing kinds and dropping unknown ones.
 */
function resolveCaptureOrder(value?: SettingValue): CaptureKind[] {
  const input = Array.isArray(value) ? value : [];
  const order: CaptureKind[] = [];

  for (const item of [...input, ...CAPTURE_KIND_ORDER]) {
    if (typeof item !== "string") {
      continue;
    }

    if (!isCaptureKind(item) || order.includes(item)) {
      continue;
    }

    order.push(item);
  }

  return order;
}

/**
 * Summary of the current capture priority for the button's Tooltip.
 */
function resolveCaptureOrderLabels(
  t: TFunction<"preferences">,
  order: CaptureKind[],
) {
  return order
    .map((kind) => {
      return translateCaptureKindLabel(t, kind);
    })
    .join(" / ");
}

/**
 * Single-column Tree nodes in the current order.
 */
function buildTreeData(
  t: TFunction<"preferences">,
  setting: PreferenceSetting,
  order: CaptureKind[],
) {
  if (setting.control.type !== "sortableTree") return [];

  const options = setting.control.options;

  return order.reduce<TreeDataNode[]>((nodes, kind) => {
    const option = options.find((item) => {
      return item.value === kind;
    });
    if (!option) return nodes;

    nodes.push({
      key: kind,
      title: renderCaptureTitle(kind, translateCaptureKindLabel(t, kind)),
    });

    return nodes;
  }, []);
}

/**
 * Renders a capture kind title; the icon comes before the text, easy to scan while dragging.
 */
function renderCaptureTitle(kind: CaptureKind, label: string) {
  return (
    <span className="flex min-w-0 items-center gap-2">
      <i
        aria-hidden="true"
        className={cn(
          resolveCaptureKindIcon(kind),
          "shrink-0 text-ant-secondary",
        )}
      />
      <span className="min-w-0 truncate">{label}</span>
    </span>
  );
}
