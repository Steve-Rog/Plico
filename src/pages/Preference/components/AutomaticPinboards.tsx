import { useMount, useUnmount } from "ahooks";
import { Alert, Button, Empty, Popconfirm, Spin, Switch } from "antd";
import { type FC, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import {
  createPinboardRule,
  deletePinboardRule,
  listPinboardRules,
  updatePinboardRule,
} from "@/commands";
import AssetImage from "@/components/AssetImage";
import { TAURI_EVENT } from "@/constants/events";
import { useClipboardGroups } from "@/hooks/useClipboardGroups";
import { useTauriListen } from "@/hooks/useTauriListen";
import { reloadSourceApps, sourceAppsState } from "@/stores/sourceApps";
import type {
  ClipboardApp,
  ClipboardUpdatedPayload,
  PinboardRule,
  PinboardRuleInput,
} from "@/types/clipboard";
import { resolveRuleSourceApp } from "../services/pinboardRuleApps";
import { LOCAL_APP_PLATFORM } from "../services/sourceAppPicker";
import PinboardRuleEditor from "./PinboardRuleEditor";

interface AutomaticPinboardsProps {
  settingId: string;
}

interface RuleRowProps {
  app: Readonly<ClipboardApp> | undefined;
  groupName: string | undefined;
  pending: string | null;
  rule: PinboardRule;
  onDelete: (rule: PinboardRule) => Promise<void>;
  onEdit: (rule: PinboardRule) => void;
  onToggle: (rule: PinboardRule, enabled: boolean) => Promise<void>;
}

/**
 * Displays the matching conditions and controls for a saved automatic pinboard rule.
 */
const RuleRow: FC<RuleRowProps> = (props) => {
  const { app, groupName, pending, rule, onDelete, onEdit, onToggle } = props;
  const { t } = useTranslation(["preferences", "clipboard", "common"]);
  const name = app?.name ?? rule.appKey;
  const type =
    rule.itemType === "any"
      ? t("pinboardRules.anyType")
      : t(`clipboard:filters.types.${rule.itemType}`);

  const edit = () => {
    onEdit(rule);
  };

  const remove = async () => {
    await onDelete(rule);
  };

  const toggle = async (enabled: boolean) => {
    await onToggle(rule, enabled);
  };

  return (
    <li className="flex flex-wrap items-center gap-x-3 gap-y-2 border-ant-split border-t px-4 py-3">
      {app?.iconPath ? (
        <AssetImage
          alt=""
          className="size-8 shrink-0 rounded-1"
          src={app.iconPath}
        />
      ) : (
        <i
          aria-hidden="true"
          className="i-lucide:app-window size-8 shrink-0 text-ant-secondary"
        />
      )}
      <div className="min-w-0 flex-1">
        <p className="m-0 truncate text-sm font-medium" title={name}>
          {name}
        </p>
        <p className="m-0 text-xs text-ant-secondary">
          {t("pinboardRules.destination", {
            group: groupName ?? t("pinboardRules.missingTarget"),
            type,
          })}
        </p>
        {!app ? (
          <p className="m-0 text-xs text-ant-secondary">
            {t("pinboardRules.unavailable")}
          </p>
        ) : null}
      </div>
      <div className="flex shrink-0 items-center gap-2">
        <Switch
          aria-label={t("pinboardRules.toggle", { app: name })}
          checked={rule.enabled}
          disabled={
            pending !== null ||
            (rule.platform !== LOCAL_APP_PLATFORM && !rule.enabled)
          }
          loading={pending === rule.id}
          onChange={toggle}
          size="small"
        />
        <Button
          aria-label={t(
            app ? "pinboardRules.editForApp" : "pinboardRules.rebindForApp",
            { app: name },
          )}
          disabled={pending !== null}
          onClick={edit}
          size="small"
          type="text"
        >
          {t(app ? "pinboardRules.edit" : "pinboardRules.rebind")}
        </Button>
        <Popconfirm
          cancelText={t("common:actions.cancel")}
          disabled={pending !== null}
          okButtonProps={{ danger: true }}
          okText={t("common:actions.delete")}
          onConfirm={remove}
          title={t("pinboardRules.confirmDelete")}
        >
          <Button
            aria-label={t("pinboardRules.deleteForApp", { app: name })}
            danger
            disabled={pending !== null}
            icon={<i aria-hidden="true" className="i-lucide:trash-2" />}
            size="small"
            type="text"
          />
        </Popconfirm>
      </div>
    </li>
  );
};

/**
 * Loads automatic pinboard rules on demand and applies edits through the Rust commands.
 */
const AutomaticPinboards: FC<AutomaticPinboardsProps> = (props) => {
  const { settingId } = props;
  const { t } = useTranslation("preferences");
  const sourceApps = useSnapshot(sourceAppsState);
  const [groupsLoaded, setGroupsLoaded] = useState(false);
  const [rules, setRules] = useState<PinboardRule[] | null>(null);
  const [loadFailed, setLoadFailed] = useState(false);
  const [editor, setEditor] = useState<"new" | PinboardRule | null>(null);
  const [editorOpen, setEditorOpen] = useState(false);
  const [pending, setPending] = useState<string | null>(null);
  const requestId = useRef(0);

  const handleGroupsLoaded = () => {
    setGroupsLoaded(true);
  };

  const groups = useClipboardGroups(handleGroupsLoaded);

  const loadRules = async () => {
    const id = ++requestId.current;
    setLoadFailed(false);

    try {
      const next = await listPinboardRules();
      if (id === requestId.current) setRules(next);
    } catch {
      if (id === requestId.current) setLoadFailed(true);
    }
  };

  const reload = () => {
    void loadRules();
  };

  const handleImport = (event: { payload: ClipboardUpdatedPayload }) => {
    if (!event.payload.imported) return;

    setEditorOpen(false);
    reload();
    void reloadSourceApps();
  };

  useMount(() => {
    reload();
    void reloadSourceApps();
  });
  useUnmount(() => {
    requestId.current += 1;
  });
  useTauriListen(TAURI_EVENT.CLIPBOARD_GROUPS_UPDATED, reload);
  useTauriListen(TAURI_EVENT.CLIPBOARD_UPDATED, handleImport);

  const openNew = () => {
    setEditor("new");
    setEditorOpen(true);
  };

  const edit = (rule: PinboardRule) => {
    setEditor(rule);
    setEditorOpen(true);
  };

  const closeEditor = () => {
    if (pending === null) setEditorOpen(false);
  };

  const unmountEditor = () => {
    setEditor(null);
  };

  const save = async (input: PinboardRuleInput) => {
    if (editor === null || pending !== null) return;

    setPending("editor");
    try {
      if (editor === "new") {
        await createPinboardRule(input);
      } else {
        await updatePinboardRule(editor.id, input);
      }
      setEditorOpen(false);
      await loadRules();
    } catch {
      // The command already showed the localized error. The draft stays open for correction.
    } finally {
      setPending(null);
    }
  };

  const toggle = async (rule: PinboardRule, enabled: boolean) => {
    if (pending !== null) return;

    const { appKey, groupId, id, itemType, platform } = rule;
    setPending(id);
    try {
      await updatePinboardRule(id, {
        appKey,
        enabled,
        groupId,
        itemType,
        platform,
      });
      await loadRules();
    } catch {
      // Keep the current row on failure. The command already showed the localized error.
    } finally {
      setPending(null);
    }
  };

  const remove = async (rule: PinboardRule) => {
    if (pending !== null) return;

    setPending(rule.id);
    try {
      await deletePinboardRule(rule.id);
      await loadRules();
    } catch {
      // Keep the current row on failure. The command already showed the localized error.
    } finally {
      setPending(null);
    }
  };

  return (
    <div data-preference-setting-id={settingId}>
      <div className="flex flex-wrap items-start justify-between gap-3 p-4">
        <div className="min-w-0 flex-1">
          <h2 className="m-0 text-base font-semibold">
            {t("schema.sections.automaticPinboards.title")}
          </h2>
          <p className="mt-1 mb-0 text-sm text-ant-secondary">
            {t("schema.settings.organizing.automaticPinboards.description")}
          </p>
        </div>
        <Button
          disabled={!groupsLoaded || groups.length === 0 || pending !== null}
          onClick={openNew}
          type="primary"
        >
          {t("pinboardRules.add")}
        </Button>
      </div>

      {loadFailed ? (
        <Alert
          action={
            <Button onClick={reload} size="small">
              {t("pinboardRules.retry")}
            </Button>
          }
          className="mx-4 mb-4"
          title={t("pinboardRules.loadFailed")}
          type="error"
        />
      ) : null}

      {rules === null && !loadFailed ? (
        <div className="flex justify-center p-4">
          <Spin />
        </div>
      ) : null}

      {rules?.length === 0 && !loadFailed ? (
        <Empty
          className="m-0! border-ant-split border-t px-4 py-5"
          description={t(
            groupsLoaded && groups.length === 0
              ? "pinboardRules.noGroups"
              : "pinboardRules.empty",
          )}
          image={Empty.PRESENTED_IMAGE_SIMPLE}
        />
      ) : null}

      {rules && rules.length > 0 ? (
        <ul className="m-0 list-none p-0">
          {rules.map((rule) => {
            const app = resolveRuleSourceApp(
              sourceApps.apps,
              {
                id: rule.appKey,
                platform: rule.platform,
                ruleMatchKey: rule.ruleMatchKey,
              },
              LOCAL_APP_PLATFORM,
            );
            const group = groups.find((entry) => {
              return entry.id === rule.groupId;
            });

            return (
              <RuleRow
                app={app}
                groupName={group?.name}
                key={rule.id}
                onDelete={remove}
                onEdit={edit}
                onToggle={toggle}
                pending={pending}
                rule={rule}
              />
            );
          })}
        </ul>
      ) : null}

      {editor ? (
        <PinboardRuleEditor
          afterClose={unmountEditor}
          busy={pending === "editor"}
          groups={groups}
          key={editor === "new" ? editor : editor.id}
          onCancel={closeEditor}
          onSave={save}
          open={editorOpen}
          rule={editor === "new" ? null : editor}
        />
      ) : null}
    </div>
  );
};

export default AutomaticPinboards;
