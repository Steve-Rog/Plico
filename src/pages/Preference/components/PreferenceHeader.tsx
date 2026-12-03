import { type GetRef, Input, Tabs } from "antd";
import type { ChangeEvent, FC, KeyboardEvent, Ref } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/utils/cn";
import { isCompositionKey } from "@/utils/typeToSearch";
import { PREFERENCE_TAB_META } from "../constants";
import type { PreferenceSection, PreferenceTab } from "../types/preferences";
import {
  translatePreferenceSection,
  translatePreferenceTab,
} from "../utils/preferenceI18n";
import type { PreferenceSearchResult } from "../utils/preferenceSearch";
import PreferenceSearchResults from "./PreferenceSearchResults";

interface PreferenceHeaderProps {
  activeSectionId: string;
  activeTab: PreferenceTab;
  searchInputRef: Ref<GetRef<typeof Input>>;
  searchQuery: string;
  searchResults: PreferenceSearchResult[];
  shouldReduceMotion: boolean;
  onPickSearchResult: (result: PreferenceSearchResult) => void;
  onSearchChange: (event: ChangeEvent<HTMLInputElement>) => void;
  onSearchClear: () => void;
  onSectionSelect: (sectionId: string) => void;
}

/**
 * Header of the Preferences main area: title, global search and section navigation.
 */
const PreferenceHeader: FC<PreferenceHeaderProps> = (props) => {
  const { t } = useTranslation(["preferences", "common"]);
  const {
    activeSectionId,
    activeTab,
    searchInputRef,
    searchQuery,
    searchResults,
    shouldReduceMotion,
    onPickSearchResult,
    onSearchChange,
    onSearchClear,
    onSectionSelect,
  } = props;

  /**
   * Enter opens the first result; Esc clears the query, and a second Esc leaves the field.
   */
  const handleSearchKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (isCompositionKey(event.nativeEvent)) return;

    if (event.key === "Enter") {
      const [first] = searchResults;
      if (!first || !searchQuery.trim()) return;

      event.preventDefault();
      onPickSearchResult(first);
      return;
    }

    if (event.key !== "Escape") return;

    event.preventDefault();
    if (searchQuery) {
      onSearchClear();
      return;
    }

    event.currentTarget.blur();
  };

  return (
    <header
      className="shrink-0 border-ant-border-secondary border-b bg-ant-container px-6 pt-4 pb-2"
      data-tauri-drag-region
    >
      <div
        className="flex items-center justify-between gap-5"
        data-tauri-drag-region
      >
        <div className="min-w-0">
          <h1 className="m-0 flex items-center gap-2 font-semibold text-ant-text text-lg leading-snug">
            <i
              aria-hidden="true"
              className={cn(
                "text-ant-primary text-lg",
                PREFERENCE_TAB_META[activeTab.id].icon,
              )}
            />
            <span className="truncate">
              {translatePreferenceTab(t, activeTab)}
            </span>
          </h1>
        </div>

        <div className="flex shrink-0 items-center">
          <div className="relative z-3 w-64">
            <Input
              allowClear
              autoCapitalize="off"
              autoCorrect="off"
              className="border-ant-border-secondary bg-ant-fill-quaternary text-ant-text"
              onChange={onSearchChange}
              onKeyDown={handleSearchKeyDown}
              placeholder={t("preferences:search.placeholder")}
              prefix={
                <i
                  aria-hidden="true"
                  className="i-lucide:search text-ant-secondary text-base"
                />
              }
              ref={searchInputRef}
              spellCheck={false}
              value={searchQuery}
            />

            <PreferenceSearchResults
              onPick={onPickSearchResult}
              query={searchQuery.trim()}
              results={searchResults}
              shouldReduceMotion={shouldReduceMotion}
            />
          </div>
        </div>
      </div>

      <SectionTabs
        activeSectionId={activeSectionId}
        onSectionSelect={onSectionSelect}
        sections={activeTab.sections}
      />
    </header>
  );
};

interface SectionTabsProps {
  activeSectionId: string;
  sections: PreferenceSection[];
  onSectionSelect: (sectionId: string) => void;
}

/**
 * Section navigation of Preferences, right under the title bar, to switch sections quickly.
 */
const SectionTabs: FC<SectionTabsProps> = (props) => {
  const { t } = useTranslation(["preferences", "common"]);
  const { activeSectionId, sections, onSectionSelect } = props;

  const items = sections.map((section) => {
    return {
      key: section.id,
      label: translatePreferenceSection(t, section, "title"),
    };
  });

  // antd Tabs moves the sections that do not fit into its "…" menu instead of cutting them off.
  return (
    <Tabs
      activeKey={activeSectionId}
      className="mt-1"
      classNames={{ header: "before:!border-b-0", item: "font-medium" }}
      items={items}
      onChange={onSectionSelect}
      size="small"
      styles={{ header: { marginBottom: 0 } }}
      tabBarGutter={20}
    />
  );
};

export default PreferenceHeader;
