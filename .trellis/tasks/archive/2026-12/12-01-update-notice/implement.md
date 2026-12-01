# Implement: update notice

1. Rust: `semver` dep, `update_notice/{mod,feed}.rs`, settings key, commands, tray item, i18n
   (Rust tray text in 3 languages), wire in `lib.rs`. `cargo fmt`, clippy, `cargo test --lib`.
2. Frontend: constants, commands, settings type, Preferences row + card, onboarding note,
   locales (it-IT, en-US, zh-CN). `biome check src`, `tsc`, Vitest, `check-i18n.mjs`.
3. Workflow: `latest.json` + pre-release flag in `release-windows.yml`.
4. Verify: release build on a throwaway data copy — no feed (real GitHub, 404) shows nothing;
   debug build with `PLICO_UPDATE_FEED` on a local server — newer / older / foreign URL / off.
   Clean up `/tmp`.
5. Review: `cs-rust-reviewer`, `cs-react-reviewer`, `cs-security-auditor` in parallel; fix.
6. ROADMAP + PASTE-PARITY row; commit; PR (draft until final).
