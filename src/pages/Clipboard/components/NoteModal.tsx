import { type GetRef, Input, Modal } from "antd";
import type { ChangeEvent, FC } from "react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { updateClipboardItemNote } from "@/commands";
import type { ClipboardItem } from "@/types/clipboard";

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

/**
 * Note editor dialog (one per list). OK calls `update_clipboard_item_note`;
 * the backend turns an empty string into NULL and applies the `autoFavorite` setting.
 */
const NoteModal: FC<NoteModalProps> = (props) => {
  const { item, onClose, onSaved } = props;
  const { t } = useTranslation(["clipboard", "common"]);

  const [value, setValue] = useState("");
  const [saving, setSaving] = useState(false);
  const textAreaRef = useRef<TextAreaRef>(null);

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
    if (!item) return;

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
        autoSize={{ maxRows: 6, minRows: 3 }}
        maxLength={256}
        onChange={handleChange}
        placeholder={t("clipboard:note.placeholder")}
        ref={textAreaRef}
        value={value}
      />
    </Modal>
  );
};

export default NoteModal;
