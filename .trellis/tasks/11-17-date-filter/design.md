# Design: date filter chip

## Contract (frontend → Rust query, not persisted)

- Rust `db/models.rs`:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase")]
  pub enum ClipboardDateFilter { Today, Yesterday, Last7Days, Last30Days }
  // ClipboardItemQuery
  pub date_filter: Option<ClipboardDateFilter>,
  ```
  Wire values: `"today"`, `"yesterday"`, `"last7Days"`, `"last30Days"` — check serde's camelCase
  of `Last7Days` gives exactly `"last7Days"` with a unit test; otherwise `#[serde(rename)]` each.
- TypeScript: `ClipboardDateFilter` union in `src/types/clipboard.ts`, `dateFilter?:` in
  `ClipboardItemQuery`; the option list (value, icon `i-lucide:calendar*`, label key) in
  `src/constants/` next to `TYPE_FILTER_OPTIONS`, ids shared with Rust (AGENTS.md cross-layer
  rule).
- No settings, no schema change, no migration.

## Bounds (Rust, pure and testable)

- `fn date_bounds<Tz: TimeZone>(filter, now: DateTime<Tz>) -> (DateTime<Utc>, Option<DateTime<Utc>>)`:
  start of the local day of `now` (`date_naive().and_hms(0,0,0)` → `from_local_datetime(...)`,
  `.earliest()`; on a missing midnight fall back to the first valid instant), minus 0 / 1 / 6 /
  29 days for the start; `Yesterday` also returns the end = start of today. Computed in local
  dates first, then converted, so a DST day is 23 or 25 hours long and the boundary stays at local
  midnight.
- Formatted with `to_rfc3339_opts(SecondsFormat::Micros, false)` → `+00:00`, the same shape as
  stored values, so `created_at >= ?` compares as strings. A unit test pins that shape against a
  value written by the capture path.
- Query builder: in the same filter function as `push_type_filter`,
  `AND clipboard_items.created_at >= ?` (+ `AND clipboard_items.created_at < ?` for Ieri).
  Count and page queries share that builder, so totals match.
- Performance: the list index is `(is_pinned, updated_at, created_at)`; a range on `created_at`
  is a filter on the scanned rows, fine for the measured 50k items (check one page time in the
  existing perf test; add an index only if a page gets slower than ~10 ms).

## Frontend

- `clipboardViewState.dateFilter: ClipboardDateFilter | null` (name equals the query field on
  purpose: same meaning). `List/index.tsx` passes `dateFilter: dateFilter ?? void 0`.
- `FilterChips.tsx`: third menu group "Data" (key prefix `date:`), chip with ✕;
  `removeLastFilterChip` order date → app → type.
- Reset: follow exactly what type / app chips do on hide / open (read `useClipboardWindow*` /
  open-selection code before changing anything).
- `ListEmpty.tsx`: a text per period when the date chip is the only filter.
- Texts: `clipboard:filters.date`, `clipboard:filters.dates.{today,yesterday,last7Days,last30Days}`,
  `clipboard:empty.date.*` in it-IT / en-US / zh-CN.

## Platform notes

- Shared code only; no `cfg`. The Windows hook already forwards Backspace and the menu is a
  frontend dropdown.

## Trade-offs

- Presets only: one click, no date picker over a non-focusable shelf (hard on Windows).
- `created_at`: matches the card label; "what did I use today" is not covered (out of scope).
- Bounds in Rust (local time zone of the process) instead of the frontend: one clock, testable.

## Rollback

- Pure feature, no data change: revert the commits.
