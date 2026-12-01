# Component Guidelines

## Component Shape

Components use `FC<Props>` and destructure `props` inside the function body.
This is the local style in `ClipboardCard`, `ClipboardGroupIcon`, and `App`.

```tsx
const ClipboardCard: FC<ClipboardCardProps> = (props) => {
  const { item, isSelected, onPointerEnter } = props;
  // ...
};
```

JSX event callbacks should be named functions in the component body. Use action
names for single-purpose handlers (`handleDragStart`, `handleContextMenu`) and
`handleXxx` for generic events.

Avoid parameter destructuring and implicit-return arrow callbacks in new
components.

## Rendering Backend-Owned Models

Render the fields returned by commands instead of recomputing backend logic:

- `ClipboardCard` dispatches by `item.kind` and displays `item.availableActions`.
- `FilesCard` consumes `fileEntries` and `filesPreviewKind`.
- Color previews use `colorPreview`, which Rust has sanitized.
- `displayCreatedAt` is formatted in Rust.
- Source app icons and image thumbnails are absolute paths prepared by Rust.

If a component needs a field that is expensive, security-sensitive, or derived
from database/OS state, add it to the Rust response model rather than deriving
it in React.

## Styling

Use Ant Design v6 components for controls and UnoCSS utilities for layout.
Colors should come from Ant Design tokens exposed through
`src/unocss/presetAntdColors.ts`, such as `text-ant-secondary`,
`bg-ant-container`, and `border-ant-border`.

Use `cn` from `@/utils/cn` for conditional classes:

```tsx
className={cn("rounded-2 border border-ant-border-secondary", {
  "border-ant-primary bg-ant-blue-1": isSelected,
})}
```

Do not concatenate class strings manually or add arbitrary pixel utilities when
Wind4 numeric spacing works.

### UnoCSS classes outside `.tsx`

By default UnoCSS scans only `.tsx` (and similar) files for class names, so a class that appeared
only in a plain `.ts` module got no CSS: blank icons (`src/constants/typeFilters.ts`, 2026-11-10;
`Onboarding/steps.ts` `i-lucide:badge-check` and the storage meter's `bg-ant-warning`, found
2026-11-13). `uno.config.ts` now adds every `.ts` under `src/` to `content.pipeline.include`; the
old `/* @unocss-include */` markers are harmless. In `vite dev` each window only gets the CSS of
the modules it loaded (routes are lazy), so a class can look missing in dev and be present in the
release build: check `dist/assets/*.css` before calling it a bug. A class built at runtime from
pieces (`` `size-${n}` ``) is never generated: write whole class names.

### Modals inside the shelf own the keyboard

The shelf's list, top bar and search listen to `keydown` on the whole window (macOS) or get keys from
the Rust hook (Windows). Enter pastes, Esc hides, Tab / arrows switch pinboards. A modal with a text
field (note) must stop those handlers: `useShelfKeyboard` returns early while `noteTarget` is set,
the tab bar (`resolveGroupKey`) ignores events from text fields. The text editor is its own window
above the shelf. Without it Enter in the editor pasted the selected card and closed the shelf
(2026-11-10). New modals: add their state to that guard.

Ant Design's own texts (OK / Annulla / empty states) follow `resolveAntdLocale` in `App.tsx`; every
app language needs its antd locale there.

### Ant Design Button Custom Icons

Use `src/components/CustomIconButton` whenever an Ant Design `Button` receives
a custom icon node, such as an UnoCSS `<i>` icon, `KeyHint`, or
`ClipboardGroupIcon`.

```tsx
<CustomIconButton
  icon={<i aria-hidden="true" className="i-lucide:refresh-cw" />}
  onClick={handleRefresh}
  size="small"
  type="text"
/>
```

Plain text-only buttons can keep using `Button`. Non-button layout icons, such
as onboarding hero icons or card badges, do not need this wrapper.

Ant Design v6.5 only resets direct `svg` children inside `.ant-btn-icon`; it no
longer gives the icon slot an inline-flex centering box. The wrapper restores
the slot styling through `Button`'s `classNames.icon` semantic slot without
adding extra DOM wrappers or global `.ant-*` overrides.

## Virtualized Scrollbars

Use `src/components/VirtuosoScroller` when wiring OverlayScrollbars into
`react-virtuoso`. The wrapper owns the OverlayScrollbars root and passes its
`scrollerRef` render-prop result directly to `Virtuoso`, so Virtuoso keeps its
native scroll viewport for range calculation, programmatic scroll, and keyboard
navigation.

The default virtual-list scrollbar behavior should use OverlayScrollbars'
`scrollbars.autoHide: "move"` option: hidden at rest, visible while the pointer
moves over the list, and hidden again when the pointer leaves or stops moving.

Keep ordinary non-virtual scroll containers separate from this component. Add a
plain scroll-area component only when a real non-virtual call site is being
converted, instead of stretching `VirtuosoScroller` across incompatible scroll
contracts.

## HTML / SVG Safety

Clipboard HTML preview is rendered as plain text. Do not add a generic shared
HTML renderer unless a real feature needs rich HTML DOM again.

Any user-provided HTML or SVG rendered into the DOM must be sanitized with
DOMPurify at the rendering boundary. Keep the sanitizer narrow to the feature
and forbid risky tags or attributes there; for example, `ClipboardGroupIcon`
sanitizes custom SVG icons before turning them into a mask image.

Do not use `dangerouslySetInnerHTML` directly in page components. If a future
feature needs it, add a small owning component that wraps DOMPurify and document
the allowed tags / forbidden attributes beside that component.

## Native Menus and Drag

`ClipboardCard` uses Rust-backed native context menus through
`popupClipboardItemMenu` instead of in-web menus. Keep this pattern for clipboard
item actions because the native route avoids known Tauri/muda lifetime issues
and keeps action availability backend-owned.

Drag-out starts through `startDragClipboardItem`; the frontend prevents the
browser drag default and lets Rust own platform drag behavior.

## Accessibility

Use semantic roles and stable focus behavior where the UI is custom:

- Clipboard cards use `role="option"` and `aria-selected`.
- Decorative icons set `aria-hidden="true"`.
- `AssetImage` receives meaningful `alt` text when source app names are known.

For Ant Design controls, prefer built-in components and their `disabled`,
`checked`, `open`, and `onClick` props rather than recreating control semantics.

## Common Mistakes

- Deriving business rules in React that Rust already returns, such as reveal
  actions or sensitive redaction.
- Adding a shared component before two real call sites need it.
- Styling Ant Design internals with global `.ant-*` selectors when semantic
  `classNames` or `styles` slots are available.
- Rendering locale text in only one language.
- Adding a preference `action` setting without `title`, `description`,
  `controlLabel`, and a `settingVisual` icon entry. Preference labels are
  derived from the setting id, so missing locale keys render as raw
  `schema.settings.*` text in the UI.
- Unmounting measured clipboard-card content during hover animations inside the
  virtualized list. Keep alternate note/original layers mounted and measure the
  active layer so Virtuoso never records a transient zero-height item.
