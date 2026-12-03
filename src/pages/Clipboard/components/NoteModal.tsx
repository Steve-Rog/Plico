import { type GetRef, Input, Modal } from "antd";
import type { ChangeEvent, FC, KeyboardEvent } from "react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { updateClipboardItemNote } from "@/commands";
import { useShelfDialog } from "@/hooks/useShelfDialog";
import type { ClipboardItem } from "@/types/clipboard";
import { formatRecordedShortcut } from "@/utils/shortcut";
import { isCompositionKey } from "@/utils/typeToSearch";

interface NoteModalProps {
  /**
   * The current edit target; null closes it. Injected from the list's single state, with a
   * stable reference
   * that changes only when a new target opens (which resets the input).
   */
  item: ClipboardItem | null;
  /**
   * Closes the dialog (after cancel or a successful save).
   */
  onClose: () => void;
  /**
   * Called after a save: the normalized note (empty means cleared, passed as null) and whether
   * the backend fired
   * auto-favorite, so the list syncs `note` / `isFavorite` in its local mirror.
   */
  onSaved: (id: string, note: string | null, autoFavorited: boolean) => void;
}

type TextAreaRef = GetRef<typeof Input.TextArea>;

const SAVE_KEY_LABEL = formatRecordedShortcut("Enter");
const NEW_LINE_KEY_LABEL = formatRecordedShortcut("Shift+Enter");
const KEY_HINT_ID = "note-modal-key-hint";

/**
 * Note editor dialog (one per list), shown as "Rename". OK or Enter calls
 * `update_clipboard_item_note`, Shift+Enter starts a new line, Esc cancels; the backend turns an
 * empty string into NULL and applies the `autoFavorite` setting.
 */
const NoteModal: FC<NoteModalProps> = (props) => {
  const { item, onClose, onSaved } = props;
  const { t } = useTranslation(["clipboard", "common"]);

  const [value, setValue] = useState("");
  const [saving, setSaving] = useState(false);
  const textAreaRef = useRef<TextAreaRef>(null);

  useShelfDialog(!!item);

  // The item reference is stable and changes only for a new target: then reset the input to that
  // item's note.
  useEffect(() => {
    if (!item) return;

    setValue(item.note ?? "");
  }, [item]);

  const handleChange = (event: ChangeEvent<HTMLTextAreaElement>) => {
    setValue(event.target.value);
  };

  const handleSave = async () => {
    if (!item || saving) return;

    setSaving(true);

    try {
      const { note, autoFavorited } = await updateClipboardItemNote(
        item.id,
        value,
      );

      onSaved(item.id, note, autoFavorited);
      onClose();
    } finally {
      setSaving(false);
    }
  };

  /**
   * Enter saves, as in a rename field; Shift+Enter keeps the textarea's new line. The Enter that
   * commits an IME composition stays in the field.
   */
  const handleKeyDown = async (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || event.shiftKey) return;
    if (isCompositionKey(event.nativeEvent)) return;

    event.preventDefault();

    try {
      await handleSave();
    } catch {
      // `call` already reported why; the dialog stays open with the text.
    }
  };

  /**
   * Focuses the input once the dialog is fully open; on Windows `autoFocus` often runs before
   * the Modal content is mounted.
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
      okText={t("common:actions.save")}
      onCancel={onClose}
      onOk={handleSave}
      open={!!item}
      title={t("clipboard:note.title")}
    >
      <Input.TextArea
        aria-describedby={KEY_HINT_ID}
        autoSize={{ maxRows: 6, minRows: 3 }}
        maxLength={256}
        onChange={handleChange}
        onKeyDown={handleKeyDown}
        placeholder={t("clipboard:note.placeholder")}
        ref={textAreaRef}
        value={value}
      />

      <p className="mt-2 mb-0 text-ant-secondary text-xs" id={KEY_HINT_ID}>
        {t("clipboard:note.keyHint", {
          newLine: NEW_LINE_KEY_LABEL,
          save: SAVE_KEY_LABEL,
        })}
      </p>
    </Modal>
  );
};

export default NoteModal;
