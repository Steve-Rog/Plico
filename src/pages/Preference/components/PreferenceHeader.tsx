import { type GetRef, Input } from "antd";
import type { ChangeEvent, FC, KeyboardEvent, Ref } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/utils/cn";
import { isCompositionKey } from "@/utils/typeToSearch";
import { PREFERENCE_TAB_ICONS } from "../constants";
import type { PreferenceTab } from "../types/preferences";
import { translatePreferenceTab } from "../utils/preferenceI18n";
import type { PreferenceSearchResult } from "../utils/preferenceSearch";
import PreferenceSearchResults from "./PreferenceSearchResults";

interface PreferenceHeaderProps {
  activeTab: PreferenceTab;
  searchInputRef: Ref<GetRef<typeof Input>>;
  searchQuery: string;
  searchResults: PreferenceSearchResult[];
  shouldReduceMotion: boolean;
  onPickSearchResult: (result: PreferenceSearchResult) => void;
  onSearchChange: (event: ChangeEvent<HTMLInputElement>) => void;
  onSearchClear: () => void;
}

/**
 * Header of the Preferences main area: page title and global search.
 */
const PreferenceHeader: FC<PreferenceHeaderProps> = (props) => {
  const { t } = useTranslation(["preferences", "common"]);
  const {
    activeTab,
    searchInputRef,
    searchQuery,
    searchResults,
    shouldReduceMotion,
    onPickSearchResult,
    onSearchChange,
    onSearchClear,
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
      className="shrink-0 border-ant-border-secondary border-b bg-ant-container px-6 py-3"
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
                PREFERENCE_TAB_ICONS[activeTab.id],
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
    </header>
  );
};

export default PreferenceHeader;
