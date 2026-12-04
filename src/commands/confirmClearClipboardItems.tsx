import { Checkbox } from "antd";
import i18n from "@/i18n";
import { registerShelfDialog } from "@/stores/shelfDialog";
import { getModalApi } from "@/utils/feedback";

type ClearClipboardItemsChoice = "favorites" | "pinned";

export interface ClearClipboardItemsOptions {
  deleteFavorites: boolean;
  deletePinned: boolean;
}

/**
 * Shows the clear-history confirmation and returns whether favorites / pinned items go too;
 * null when cancelled.
 */
export const confirmClearClipboardItems =
  async (): Promise<ClearClipboardItemsOptions | null> => {
    let choices: ClearClipboardItemsChoice[] = [];

    const handleChoicesChange = (nextChoices: ClearClipboardItemsChoice[]) => {
      choices = [...nextChoices];
    };

    return await new Promise<ClearClipboardItemsOptions | null>((resolve) => {
      const closeDialog = registerShelfDialog();

      getModalApi().confirm({
        afterClose: closeDialog,
        cancelText: i18n.t("common:actions.cancel"),
        centered: true,
        content: (
          <div className="flex flex-col gap-3">
            <p className="m-0">{i18n.t("commands:clearConfirm.content")}</p>
            <Checkbox.Group
              className="flex flex-wrap gap-x-5 gap-y-2"
              defaultValue={[]}
              onChange={handleChoicesChange}
            >
              <Checkbox value="favorites">
                {i18n.t("commands:clearConfirm.deleteFavorites")}
              </Checkbox>
              <Checkbox value="pinned">
                {i18n.t("commands:clearConfirm.deletePinned")}
              </Checkbox>
            </Checkbox.Group>
          </div>
        ),
        okButtonProps: { danger: true },
        okText: i18n.t("common:actions.clear"),
        onCancel: () => {
          resolve(null);
        },
        onOk: () => {
          resolve({
            deleteFavorites: choices.includes("favorites"),
            deletePinned: choices.includes("pinned"),
          });
        },
        title: i18n.t("commands:clearConfirm.title"),
      });
    });
  };
