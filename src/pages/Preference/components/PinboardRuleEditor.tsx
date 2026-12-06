import { Button, Form, Modal, Select } from "antd";
import { type FC, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import { TYPE_FILTER_OPTIONS } from "@/constants/typeFilters";
import { reloadSourceApps, sourceAppsState } from "@/stores/sourceApps";
import type {
  ClipboardApp,
  ClipboardGroupRecord,
  PinboardRule,
  PinboardRuleInput,
  PinboardRuleItemType,
} from "@/types/clipboard";
import { log } from "@/utils/log";
import { resolveRuleSourceApp } from "../services/pinboardRuleApps";
import { LOCAL_APP_PLATFORM, pickSourceApp } from "../services/sourceAppPicker";

interface PinboardRuleEditorProps {
  groups: ClipboardGroupRecord[];
  rule: PinboardRule | null;
  busy: boolean;
  open: boolean;
  afterClose: () => void;
  onCancel: () => void;
  onSave: (input: PinboardRuleInput) => Promise<void>;
}

/**
 * Edits one rule. An unresolved app is kept as a selectable value until the user rebinds it.
 */
const PinboardRuleEditor: FC<PinboardRuleEditorProps> = (props) => {
  const { groups, rule, busy, open, afterClose, onCancel, onSave } = props;
  const { t } = useTranslation(["preferences", "clipboard", "common"]);
  const sourceApps = useSnapshot(sourceAppsState);
  const [app, setApp] = useState<Pick<
    ClipboardApp,
    "id" | "platform" | "ruleMatchKey"
  > | null>(
    rule
      ? {
          id: rule.appKey,
          platform: rule.platform,
          ruleMatchKey: rule.ruleMatchKey,
        }
      : null,
  );
  const [itemType, setItemType] = useState<PinboardRuleItemType>(
    rule?.itemType ?? "any",
  );
  const [groupId, setGroupId] = useState(rule?.groupId ?? groups[0]?.id ?? "");
  const [pickingApp, setPickingApp] = useState(false);

  const localApps = sourceApps.apps.filter((entry) => {
    return entry.platform === LOCAL_APP_PLATFORM;
  });
  const appOptions = localApps.map((entry) => {
    return { label: entry.name, value: entry.id };
  });
  const selectedApp = app
    ? resolveRuleSourceApp(localApps, app, LOCAL_APP_PLATFORM)
    : void 0;
  const selectedAppUnavailable = app !== null && !selectedApp;
  const unavailableValue = `unavailable:${app?.id ?? ""}`;
  if (selectedAppUnavailable) {
    appOptions.unshift({ label: app.id, value: unavailableValue });
  }

  const typeOptions = [
    { label: t("pinboardRules.anyType"), value: "any" },
    ...TYPE_FILTER_OPTIONS.map(({ value }) => {
      return { label: t(`clipboard:filters.types.${value}`), value };
    }),
  ];
  const groupOptions = groups.map((group) => {
    return { label: group.name, value: group.id };
  });
  const validGroup = groups.some((group) => {
    return group.id === groupId;
  });
  const canSave = app !== null && validGroup && !pickingApp;

  const chooseApp = (id: string) => {
    const selected = localApps.find((entry) => {
      return entry.id === id;
    });
    if (selected) setApp(selected);
  };

  const addAppFromFile = async () => {
    setPickingApp(true);

    try {
      const selected = await pickSourceApp(t);
      if (selected) setApp(selected);
    } catch (error) {
      log.warn("pick an app for an automatic pinboard rule failed", error);
    } finally {
      setPickingApp(false);
    }
  };

  const save = async () => {
    if (!app || !canSave || busy) return;

    await onSave({
      appKey: app.id,
      groupId,
      itemType,
      platform: app.platform,
    });
  };

  return (
    <Modal
      afterClose={afterClose}
      cancelText={t("common:actions.cancel")}
      closable={!busy && !pickingApp}
      confirmLoading={busy}
      keyboard={!busy && !pickingApp}
      mask={{ closable: false }}
      okButtonProps={{ disabled: !canSave }}
      okText={t("common:actions.save")}
      onCancel={onCancel}
      onOk={save}
      open={open}
      title={t(rule ? "pinboardRules.edit" : "pinboardRules.add")}
    >
      <Form layout="vertical" onFinish={save}>
        <Form.Item
          extra={selectedAppUnavailable ? t("pinboardRules.unavailable") : null}
          htmlFor="pinboard-rule-app"
          label={t("pinboardRules.sourceApp")}
        >
          <Select
            disabled={busy || pickingApp}
            id="pinboard-rule-app"
            loading={sourceApps.loading}
            onChange={chooseApp}
            options={appOptions}
            placeholder={t("pinboardRules.chooseApp")}
            showSearch={{ optionFilterProp: "label" }}
            value={selectedAppUnavailable ? unavailableValue : selectedApp?.id}
          />
          <div className="mt-2 flex flex-wrap gap-2">
            <Button
              disabled={busy}
              loading={pickingApp}
              onClick={addAppFromFile}
              size="small"
            >
              {t("pinboardRules.chooseAppFile")}
            </Button>
            <Button
              disabled={busy || pickingApp}
              loading={sourceApps.loading}
              onClick={reloadSourceApps}
              size="small"
            >
              {t("schema.settings.source.appTransfer.refreshApps")}
            </Button>
          </div>
        </Form.Item>
        <Form.Item htmlFor="pinboard-rule-type" label={t("pinboardRules.type")}>
          <Select<PinboardRuleItemType>
            disabled={busy}
            id="pinboard-rule-type"
            onChange={setItemType}
            options={typeOptions}
            value={itemType}
          />
        </Form.Item>
        <Form.Item
          htmlFor="pinboard-rule-group"
          label={t("pinboardRules.target")}
        >
          <Select
            disabled={busy}
            id="pinboard-rule-group"
            onChange={setGroupId}
            options={groupOptions}
            placeholder={t("pinboardRules.chooseTarget")}
            value={validGroup ? groupId : void 0}
          />
        </Form.Item>
      </Form>
    </Modal>
  );
};

export default PinboardRuleEditor;
