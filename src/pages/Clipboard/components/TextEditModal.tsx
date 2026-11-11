import { Alert, type GetRef, Input, Modal } from "antd";
import type { ChangeEvent, FC, KeyboardEvent } from "react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { updateClipboardItemText } from "@/commands";
import type { ClipboardItem } from "@/types/clipboard";
import { log } from "@/utils/log";

export interface TextEditTarget {
  item: ClipboardItem;
  /** Full plain text loaded from Rust (the list only carries the summary). */
  text: string;
}

interface TextEditModalProps {
  /** What is being edited; null closes the editor. */
  target: TextEditTarget | null;
  onClose: () => void;
  /** Called with the refreshed item returned by Rust. */
  onSaved: (item: ClipboardItem) => void;
}

type TextAreaRef = GetRef<typeof Input.TextArea>;

/**
 * Editor for the text of a text item (single instance owned by the list). Rich text (HTML / RTF)
 * is edited as its plain text and saved as plain text; the editor warns about it.
 */
const TextEditModal: FC<TextEditModalProps> = (props) => {
  const { target, onClose, onSaved } = props;
  const item = target?.item ?? null;
  const { t } = useTranslation(["clipboard", "common"]);

  const [value, setValue] = useState("");
  const [saving, setSaving] = useState(false);
  const textAreaRef = useRef<TextAreaRef>(null);

  const isRichText = item?.subKind === "html" || item?.subKind === "rtf";
  const canSave = value.trim().length > 0;

  useEffect(() => {
    if (!target) return;

    setValue(target.text);
  }, [target]);

  const handleChange = (event: ChangeEvent<HTMLTextAreaElement>) => {
    setValue(event.target.value);
  };

  const handleSave = async () => {
    if (!item || !canSave) return;

    setSaving(true);

    try {
      const updated = await updateClipboardItemText(item.id, value);
      if (updated) onSaved(updated);

      onClose();
    } catch (error) {
      // `updateClipboardItemText` already showed the error: keep the editor open with the text.
      log.warn("save edited text failed", error);
    } finally {
      setSaving(false);
    }
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey)) return;

    event.preventDefault();
    void handleSave();
  };

  /**
   * Focuses the text area once the modal is fully open (on Windows `autoFocus` can run too early).
   */
  const handleAfterOpenChange = (open: boolean) => {
    if (!open) return;

    requestAnimationFrame(() => {
      textAreaRef.current?.focus({ cursor: "end" });
    });
  };

  return (
    <Modal
      afterOpenChange={handleAfterOpenChange}
      confirmLoading={saving}
      destroyOnHidden
      okButtonProps={{ disabled: !canSave }}
      okText={t("common:actions.save")}
      onCancel={onClose}
      onOk={handleSave}
      open={!!target}
      title={t("clipboard:textEdit.title")}
      width={560}
    >
      {isRichText && (
        <Alert
          className="mb-3"
          showIcon
          title={t("clipboard:textEdit.richTextWarning")}
          type="warning"
        />
      )}
      <Input.TextArea
        autoSize={{ maxRows: 14, minRows: 5 }}
        onChange={handleChange}
        onKeyDown={handleKeyDown}
        placeholder={t("clipboard:textEdit.placeholder")}
        ref={textAreaRef}
        value={value}
      />
    </Modal>
  );
};

export default TextEditModal;
