import { Button, Divider, Select } from "antd";
import { type FC, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import { deleteUnreferencedClipboardApps } from "@/commands";
import AssetImage from "@/components/AssetImage";
import {
  refreshSourceApps,
  removeSourceApps,
  sourceAppsState,
} from "@/stores/sourceApps";
import type { Settings } from "@/types/settings";
import { log } from "@/utils/log";
import { pickSourceApp } from "../services/sourceAppPicker";
import type {
  PreferenceSetting,
  PreferenceSettingChangeHandler,
} from "../types/preferences";
import {
  type AppOption,
  ignoredAppOptions,
  toAppOptions,
} from "../utils/ignoredApps";

interface IgnoredAppsProps {
  excludedAppsSetting: PreferenceSetting;
  settings: Settings;
  onChange: PreferenceSettingChangeHandler;
}

/** The icon of an app, or a generic one when its file is missing. */
const AppIcon: FC<{ iconPath: string | null }> = (props) => {
  const { iconPath } = props;

  if (!iconPath) {
    return (
      <i
        aria-hidden="true"
        className="i-lucide:app-window size-6 shrink-0 text-ant-secondary"
      />
    );
  }

  return <AssetImage alt="" className="size-6 shrink-0" src={iconPath} />;
};

/**
 * The apps Plico never saves from: a search field adds one, each has its own remove button.
 */
const IgnoredApps: FC<IgnoredAppsProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { excludedAppsSetting, settings, onChange } = props;
  const sourceApps = useSnapshot(sourceAppsState);
  const excludedAppIds = settings.clipboard.filters.excludedAppIds;
  const [open, setOpen] = useState(false);
  const [picking, setPicking] = useState(false);

  const apps = useMemo(() => {
    return toAppOptions(sourceApps.apps);
  }, [sourceApps.apps]);

  const available = apps.filter((app) => {
    return !excludedAppIds.includes(app.value);
  });
  // Before the app list arrives nothing is shown, or every id would flash instead of its name.
  const ignored =
    apps.length === 0 && sourceApps.loading
      ? []
      : ignoredAppOptions(excludedAppIds, apps);

  const addApp = async (id: string) => {
    if (excludedAppIds.includes(id)) return;

    await onChange(excludedAppsSetting, [...excludedAppIds, id]);
  };

  const removeApp = async (id: string) => {
    const nextIds = excludedAppIds.filter((excludedId) => {
      return excludedId !== id;
    });
    await onChange(excludedAppsSetting, nextIds);

    const deletedIds = await deleteUnreferencedClipboardApps([id]);
    removeSourceApps(deletedIds);
  };

  /** Picks an app the list does not have from its file. */
  const pickApp = async () => {
    setOpen(false);
    setPicking(true);

    try {
      const picked = await pickSourceApp(t);
      if (picked) await addApp(picked.id);
    } catch (error) {
      log.warn("add source app failed", error);
    } finally {
      setPicking(false);
    }
  };

  /** The list opens with the apps running now. */
  const handleOpenChange = (nextOpen: boolean) => {
    setOpen(nextOpen);
    if (nextOpen) void refreshSourceApps(excludedAppIds);
  };

  return (
    <div
      className="flex flex-col gap-3"
      data-preference-setting-id={excludedAppsSetting.id}
    >
      <Select<string, AppOption>
        aria-label={t("schema.settings.source.appTransfer.addApp")}
        className="w-full"
        loading={picking || sourceApps.loading}
        onOpenChange={handleOpenChange}
        onSelect={addApp}
        open={open}
        optionRender={renderAppOption}
        options={available}
        placeholder={t("schema.settings.source.appTransfer.searchPlaceholder")}
        popupRender={(menu) => {
          return (
            <>
              {menu}
              <Divider className="my-1" />
              <Button
                block
                className="justify-start"
                icon={<i className="i-lucide:folder-open text-base" />}
                onClick={pickApp}
                type="text"
              >
                {t("schema.settings.source.appTransfer.pickFile")}
              </Button>
            </>
          );
        }}
        showSearch={{ filterOption: matchesApp }}
        value={null}
      />

      {ignored.length === 0 ? (
        <p className="m-0 py-3 text-center text-ant-secondary text-sm">
          {t("schema.settings.source.appTransfer.empty")}
        </p>
      ) : (
        <ul className="m-0 grid list-none grid-cols-2 gap-2 p-0">
          {ignored.map((app) => {
            const remove = () => {
              void removeApp(app.value);
            };

            return (
              <li
                className="flex min-w-0 items-center gap-2.5 rounded-2 border border-ant-border-secondary bg-ant-fill-quaternary py-1.5 pr-1.5 pl-3"
                key={app.value}
              >
                <AppIcon iconPath={app.iconPath} />
                <span
                  className="min-w-0 flex-1 truncate text-sm"
                  title={app.label}
                >
                  {app.label}
                </span>
                <Button
                  aria-label={t(
                    "schema.settings.source.appTransfer.removeApp",
                    {
                      app: app.label,
                    },
                  )}
                  className="text-ant-tertiary"
                  icon={<i className="i-lucide:x text-base" />}
                  onClick={remove}
                  size="small"
                  type="text"
                />
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
};

export default IgnoredApps;

/** Searches app names and bundle ids / executable paths. */
function matchesApp(query: string, app?: AppOption) {
  const text = query.trim().toLocaleLowerCase();

  return `${app?.label}\n${app?.value}`.toLocaleLowerCase().includes(text);
}

function renderAppOption(option: { data: AppOption }) {
  const { iconPath, label } = option.data;

  return (
    <span className="flex min-w-0 items-center gap-2.5">
      <AppIcon iconPath={iconPath} />
      <span className="truncate">{label}</span>
    </span>
  );
}
