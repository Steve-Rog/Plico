import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { Form, type GetRef, Input, Modal } from "antd";
import type { FC, KeyboardEvent, MouseEvent } from "react";
import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  importClipboardGroupSvg,
  setClipboardWindowAutoHideSuspended,
} from "@/commands";
import CustomIconButton from "@/components/CustomIconButton";
import Tooltip from "@/components/Tooltip";
import { useShelfDialog } from "@/hooks/useShelfDialog";
import type {
  ClipboardGroupIcon as ClipboardGroupIconValue,
  ClipboardGroupInput,
  ClipboardGroupRecord,
} from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { isWin } from "@/utils/is";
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

/** Wide enough for the twelve preset icons and the custom one on a single row. */
const COMPACT_WIDTH = 560;

const COMPACT_LABEL_CLASS =
  "w-14 shrink-0 text-ant-secondary text-sm leading-8";

const NAME_RULES = [{ required: true, whitespace: true }];

type GroupModalMode = "create" | "edit";
type InputRef = GetRef<typeof Input>;

interface ClipboardGroupFormValues {
  color: string;
  icon: ClipboardGroupIconValue;
  name: string;
}

interface ClipboardGroupModalProps {
  /**
   * Shelf layout: the shelf window is only 340 pt tall, so the dialog uses short rows and fits
   * inside it. Preferences keeps the roomy layout.
   */
  compact?: boolean;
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
  const { compact = false, group, mode, onCancel, onSubmit, open } = props;
  const { t } = useTranslation(["clipboard", "common"]);
  const [form] = Form.useForm<ClipboardGroupFormValues>();

  const [submitting, setSubmitting] = useState(false);
  const nameInputRef = useRef<InputRef>(null);
  const icon = Form.useWatch("icon", form) ?? DEFAULT_GROUP_ICON;
  const color = Form.useWatch("color", form) ?? "";

  const labelId = useId();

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

  const nameInput = (
    <Input
      aria-labelledby={compact ? `${labelId}-name` : void 0}
      maxLength={32}
      onPressEnter={handleNamePressEnter}
      placeholder={t("clipboard:groups.namePlaceholder")}
      ref={nameInputRef}
    />
  );

  const colorSwatches = (
    <div className="flex items-center gap-2">
      {["", ...PINBOARD_COLORS].map((swatch) => {
        const selected = color === swatch;

        return (
          <button
            aria-label={swatch || t("clipboard:groups.noColor")}
            aria-pressed={selected}
            className={cn(
              "flex cursor-pointer items-center justify-center rounded-full border border-ant-border bg-ant-container p-0 outline-2 outline-solid outline-transparent outline-offset-2 transition-colors",
              {
                "outline-ant-primary": selected,
                "size-5": compact,
                "size-6": !compact,
              },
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
  );

  const presetIcons = PRESET_GROUP_ICONS.map((presetIcon) => {
    const selected = icon === presetIcon;

    return (
      <button
        aria-pressed={selected}
        className={cn(
          "flex shrink-0 cursor-pointer items-center justify-center border border-ant-border bg-ant-container transition-colors",
          {
            "border-ant-primary bg-ant-primary": selected,
            "hover:bg-ant-fill-tertiary": !selected,
            "rounded-1.5 size-7": compact,
            "rounded-2 size-9": !compact,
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
  });

  const removeIconButton = customIconSelected ? (
    <CustomIconButton
      aria-label={t("clipboard:groups.removeIcon")}
      icon={<i aria-hidden="true" className="i-lucide:trash-2 text-sm!" />}
      onClick={removeCustomIcon}
      size={compact ? "small" : "middle"}
      title={t("clipboard:groups.removeIcon")}
    />
  ) : null;

  const customIconLabel = t(
    customIconSelected
      ? "clipboard:groups.customIcon"
      : "clipboard:groups.useCustomIcon",
  );

  const hiddenFields = (
    <>
      <Form.Item hidden name="icon">
        <Input />
      </Form.Item>

      <Form.Item hidden name="color">
        <Input />
      </Form.Item>
    </>
  );

  /**
   * Shelf: three short rows with the label on the left and every icon on one row, so the whole
   * dialog fits the short shelf window instead of running off its bottom.
   */
  const renderCompactFields = () => {
    return (
      <div className="flex flex-col gap-3 pt-1">
        <div className="flex items-start gap-3">
          <span className={COMPACT_LABEL_CLASS} id={`${labelId}-name`}>
            {t("clipboard:groups.name")}
          </span>
          <Form.Item
            className="m-0 flex-1"
            // No visible Form.Item label here: name it, or "required" says the raw field key.
            messageVariables={{ label: t("clipboard:groups.name") }}
            name="name"
            rules={NAME_RULES}
          >
            {nameInput}
          </Form.Item>
        </div>

        <fieldset
          aria-labelledby={`${labelId}-color`}
          className="m-0 flex min-w-0 items-center gap-3 border-0 p-0"
        >
          <span className={COMPACT_LABEL_CLASS} id={`${labelId}-color`}>
            {t("clipboard:groups.color")}
          </span>
          {colorSwatches}
        </fieldset>

        <fieldset
          aria-labelledby={`${labelId}-icon`}
          className="m-0 flex min-w-0 items-center gap-3 border-0 p-0"
        >
          <span className={COMPACT_LABEL_CLASS} id={`${labelId}-icon`}>
            {t("clipboard:groups.icon")}
          </span>
          <div className="flex items-center gap-1">
            {presetIcons}

            <Tooltip title={customIconLabel}>
              <button
                aria-label={customIconLabel}
                aria-pressed={customIconSelected}
                className={cn(
                  "flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-1.5 border border-ant-border border-dashed bg-ant-container transition-colors",
                  {
                    "border-ant-primary border-solid bg-ant-primary":
                      customIconSelected,
                    "hover:bg-ant-fill-tertiary": !customIconSelected,
                  },
                )}
                onClick={importSvg}
                type="button"
              >
                {customIconSelected ? (
                  <ClipboardGroupIcon icon={icon} selected />
                ) : (
                  <i
                    aria-hidden="true"
                    className="i-lucide:upload text-ant-secondary text-sm"
                  />
                )}
              </button>
            </Tooltip>

            {removeIconButton}
          </div>
        </fieldset>
      </div>
    );
  };

  const renderFields = () => {
    return (
      <>
        <Form.Item
          label={t("clipboard:groups.name")}
          name="name"
          rules={NAME_RULES}
        >
          {nameInput}
        </Form.Item>

        <Form.Item label={t("clipboard:groups.color")}>
          {colorSwatches}
        </Form.Item>

        <Form.Item label={t("clipboard:groups.icon")}>
          <div className="flex flex-col gap-3">
            <div className="grid grid-cols-6 gap-2">{presetIcons}</div>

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
                {customIconLabel}
              </CustomIconButton>

              {removeIconButton}
            </div>
          </div>
        </Form.Item>
      </>
    );
  };

  return (
    <Modal
      afterOpenChange={handleAfterOpenChange}
      centered={compact}
      classNames={{
        mask: cn({
          "rounded-2": compact && isWin,
          "rounded-4": compact && !isWin,
        }),
      }}
      confirmLoading={submitting}
      destroyOnHidden
      mask={{ closable: false }}
      okText={t("common:actions.save")}
      onCancel={onCancel}
      onOk={handleSubmit}
      open={open}
      title={title}
      width={compact ? COMPACT_WIDTH : void 0}
    >
      <Form<ClipboardGroupFormValues>
        form={form}
        initialValues={buildInitialValues(group)}
        layout="vertical"
      >
        {hiddenFields}
        {compact ? renderCompactFields() : renderFields()}
      </Form>
    </Modal>
  );
};

export default ClipboardGroupModal;
