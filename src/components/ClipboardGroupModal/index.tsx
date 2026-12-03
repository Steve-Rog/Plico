import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { Form, type GetRef, Input, Modal } from "antd";
import type { FC, KeyboardEvent, MouseEvent } from "react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  importClipboardGroupSvg,
  setClipboardWindowAutoHideSuspended,
} from "@/commands";
import CustomIconButton from "@/components/CustomIconButton";
import { useShelfDialog } from "@/hooks/useShelfDialog";
import type {
  ClipboardGroupIcon as ClipboardGroupIconValue,
  ClipboardGroupInput,
  ClipboardGroupRecord,
} from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { isCompositionKey } from "@/utils/typeToSearch";
import ClipboardGroupIcon, { isCustomSvgIcon } from "../ClipboardGroupIcon";

const DEFAULT_GROUP_ICON = "i-lets-icons:folder";

/**
 * Pinboard tab colors (Paste-style dots); `""` = no color.
 */
export const PINBOARD_COLORS = [
  "#ff453a",
  "#ff9f0a",
  "#ffd60a",
  "#32d74b",
  "#64d2ff",
  "#0a84ff",
  "#bf5af2",
  "#ff375f",
];

const PRESET_GROUP_ICONS: ClipboardGroupIconValue[] = [
  DEFAULT_GROUP_ICON,
  "i-lets-icons:star",
  "i-lets-icons:book",
  "i-lets-icons:bookmark",
  "i-lets-icons:box",
  "i-lets-icons:database",
  "i-lets-icons:code",
  "i-lets-icons:link",
  "i-lets-icons:notebook",
  "i-lets-icons:calendar",
  "i-lets-icons:bell",
  "i-lets-icons:setting-line",
];

type GroupModalMode = "create" | "edit";
type InputRef = GetRef<typeof Input>;

interface ClipboardGroupFormValues {
  color: string;
  icon: ClipboardGroupIconValue;
  name: string;
}

interface ClipboardGroupModalProps {
  group: ClipboardGroupRecord | null;
  mode: GroupModalMode;
  onCancel: () => void;
  onSubmit: (input: ClipboardGroupInput) => Promise<void>;
  open: boolean;
}

/**
 * Initial form values of the pinboard dialog.
 */
const buildInitialValues = (
  group: ClipboardGroupRecord | null,
): ClipboardGroupFormValues => {
  return {
    color: group?.color ?? "",
    icon: group?.icon ?? DEFAULT_GROUP_ICON,
    name: group?.name ?? "",
  };
};

/**
 * Shared create / edit dialog for custom pinboards.
 */
const ClipboardGroupModal: FC<ClipboardGroupModalProps> = (props) => {
  const { group, mode, onCancel, onSubmit, open } = props;
  const { t } = useTranslation(["clipboard", "common"]);
  const [form] = Form.useForm<ClipboardGroupFormValues>();

  const [submitting, setSubmitting] = useState(false);
  const nameInputRef = useRef<InputRef>(null);
  const icon = Form.useWatch("icon", form) ?? DEFAULT_GROUP_ICON;
  const color = Form.useWatch("color", form) ?? "";

  useShelfDialog(open);

  useEffect(() => {
    if (!open) return;

    form.setFieldsValue(buildInitialValues(group));
  }, [form, group, open]);

  /**
   * Focuses the name input once the dialog is open.
   */
  const handleAfterOpenChange = (nextOpen: boolean) => {
    if (!nextOpen) return;

    requestAnimationFrame(() => {
      nameInputRef.current?.focus({ cursor: "end" });
    });
  };

  /**
   * Submits the form; the caller decides whether it creates or updates.
   */
  const handleSubmit = async () => {
    const values = await form.validateFields();

    setSubmitting(true);

    try {
      await onSubmit({
        color: values.color || null,
        icon: values.icon,
        isHidden: group?.isHidden ?? false,
        name: values.name,
      });
    } finally {
      setSubmitting(false);
    }
  };

  /**
   * Enter in the name field saves, like OK; the Enter that commits an IME composition (WebKit
   * sends it with key code 229 after `compositionend`) stays in the field.
   */
  const handleNamePressEnter = async (
    event: KeyboardEvent<HTMLInputElement>,
  ) => {
    if (isCompositionKey(event.nativeEvent) || submitting) return;

    event.preventDefault();

    try {
      await handleSubmit();
    } catch {
      // An empty name is shown under the field; a failed save was already reported.
    }
  };

  /**
   * Picks a pinboard color (or none).
   */
  const handleColorClick = (event: MouseEvent<HTMLButtonElement>) => {
    form.setFieldValue("color", event.currentTarget.dataset.color ?? "");
  };

  /**
   * Picks a preset icon.
   */
  const handlePresetIconClick = (event: MouseEvent<HTMLButtonElement>) => {
    const nextIcon = event.currentTarget.dataset.icon;
    if (!nextIcon) return;

    form.setFieldValue("icon", nextIcon);
  };

  /**
   * Picks an SVG file with the Tauri dialog and lets Rust read and check it.
   */
  const importSvg = async () => {
    await setClipboardWindowAutoHideSuspended(true);

    try {
      const selected = await openFileDialog({
        filters: [{ extensions: ["svg"], name: "SVG" }],
        multiple: false,
      });
      if (typeof selected !== "string") return;

      const svg = await importClipboardGroupSvg(selected);
      form.setFieldValue("icon", svg);
    } finally {
      await setClipboardWindowAutoHideSuspended(false);
    }
  };

  /**
   * Removes the current custom SVG and falls back to the default preset icon.
   */
  const removeCustomIcon = () => {
    form.setFieldValue("icon", DEFAULT_GROUP_ICON);
  };

  const title =
    mode === "create" ? t("clipboard:groups.add") : t("clipboard:groups.edit");
  const customIconSelected = isCustomSvgIcon(icon);

  return (
    <Modal
      afterOpenChange={handleAfterOpenChange}
      confirmLoading={submitting}
      destroyOnHidden
      mask={{ closable: false }}
      okText={t("common:actions.save")}
      onCancel={onCancel}
      onOk={handleSubmit}
      open={open}
      title={title}
    >
      <Form<ClipboardGroupFormValues>
        form={form}
        initialValues={buildInitialValues(group)}
        layout="vertical"
      >
        <Form.Item
          label={t("clipboard:groups.name")}
          name="name"
          rules={[{ required: true, whitespace: true }]}
        >
          <Input
            maxLength={32}
            onPressEnter={handleNamePressEnter}
            placeholder={t("clipboard:groups.namePlaceholder")}
            ref={nameInputRef}
          />
        </Form.Item>

        <Form.Item hidden name="icon">
          <Input />
        </Form.Item>

        <Form.Item hidden name="color">
          <Input />
        </Form.Item>

        <Form.Item label={t("clipboard:groups.color")}>
          <div className="flex items-center gap-2">
            {["", ...PINBOARD_COLORS].map((swatch) => {
              const selected = color === swatch;

              return (
                <button
                  aria-label={swatch || t("clipboard:groups.noColor")}
                  className={cn(
                    "flex size-6 cursor-pointer items-center justify-center rounded-full border border-ant-border bg-ant-container p-0 outline-2 outline-solid outline-transparent outline-offset-2 transition-colors",
                    { "outline-ant-primary": selected },
                  )}
                  data-color={swatch}
                  key={swatch || "none"}
                  onClick={handleColorClick}
                  style={swatch ? { background: swatch } : void 0}
                  type="button"
                >
                  {swatch ? null : (
                    <i
                      aria-hidden="true"
                      className="i-lucide:ban text-ant-tertiary text-xs"
                    />
                  )}
                </button>
              );
            })}
          </div>
        </Form.Item>

        <Form.Item label={t("clipboard:groups.icon")}>
          <div className="flex flex-col gap-3">
            <div className="grid grid-cols-6 gap-2">
              {PRESET_GROUP_ICONS.map((presetIcon) => {
                const selected = icon === presetIcon;

                return (
                  <button
                    className={cn(
                      "flex size-9 cursor-pointer items-center justify-center rounded-2 border border-ant-border bg-ant-container transition-colors",
                      {
                        "border-ant-primary bg-ant-primary": selected,
                        "hover:bg-ant-fill-tertiary": !selected,
                      },
                    )}
                    data-icon={presetIcon}
                    key={presetIcon}
                    onClick={handlePresetIconClick}
                    type="button"
                  >
                    <ClipboardGroupIcon icon={presetIcon} selected={selected} />
                  </button>
                );
              })}
            </div>

            <div className="flex gap-2">
              <CustomIconButton
                className="flex-1"
                icon={
                  <ClipboardGroupIcon
                    icon={icon}
                    selected={customIconSelected}
                  />
                }
                onClick={importSvg}
              >
                {t(
                  customIconSelected
                    ? "clipboard:groups.customIcon"
                    : "clipboard:groups.useCustomIcon",
                )}
              </CustomIconButton>

              {customIconSelected ? (
                <CustomIconButton
                  icon={
                    <i
                      aria-hidden="true"
                      className="i-lucide:trash-2 text-sm!"
                    />
                  }
                  onClick={removeCustomIcon}
                  title={t("clipboard:groups.removeIcon")}
                />
              ) : null}
            </div>
          </div>
        </Form.Item>
      </Form>
    </Modal>
  );
};

export default ClipboardGroupModal;
