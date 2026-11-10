# Design polish with the Plico identity

## Decisions (user, 2026-11-11)
- Style: Plico identity (coral accent, warm graphite/ink surfaces), not a Paste clone.
- Scope: shelf + Preferences (onboarding follows through the shared theme).

## Done in the first pass
- Ant Design theme tokens from `branding/plico/tokens` (`src/constants/brand.ts`,
  `useAppTheme.ts`): coral primary on ink/graphite in dark, deep coral (#AD3D26) on paper in light,
  ink text on coral buttons, system font stack.
- Text on accent backgrounds uses `text-ant-bg-base` (ink on coral, paper on deep coral).
- Shelf panel: ink / paper glass with a warm rim and a soft drop shadow.
- Cards: rounder (16 px), larger shadow, thinner coral selection ring, coral number badges.

## Acceptance Criteria
- [x] Shelf and Preferences show the Plico colors in dark mode (checked by eye, 2026-11-11).
- [ ] Light mode looked at (not checked yet).
- [ ] User happy with the look; follow-up tweaks from their feedback.
