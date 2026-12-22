# Third-party sources for the `cs-*` skills and agents

The Plico skills (`.claude/skills/cs-*`) and agents (`.claude/agents/cs-*`) were written for this
repository, adapting ideas, structure and checklists from the following MIT-licensed projects:

- **addyosmani/agent-skills** — Copyright (c) 2025 Addy Osmani — MIT License.
  `code-review-and-quality`, `frontend-ui-engineering`, `debugging-and-error-recovery`,
  `security-and-hardening`, agents `code-reviewer`, `security-auditor`.
  https://github.com/addyosmani/agent-skills (commit 301b02b)
- **affaan-m/ecc** — Copyright (c) 2026 Affaan Mustafa — MIT License.
  agents `rust-reviewer`, `react-reviewer`, `typescript-reviewer`, `security-reviewer`;
  skills `rust-patterns`, `verification-loop`, `windows-desktop-e2e`, `i18n-sync`, `react-performance`.
  https://github.com/affaan-m/ecc (commit d2ef268)
- **obra/superpowers** — MIT License — "systematic debugging" and "verification before completion" principles.
  https://github.com/obra/superpowers

MIT License terms (applies to the adapted portions):

> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
> documentation files (the "Software"), to deal in the Software without restriction, including without limitation
> the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and
> to permit persons to whom the Software is furnished to do so, subject to the following conditions:
> The above copyright notice and this permission notice shall be included in all copies or substantial portions
> of the Software.
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED.

The Trellis workflow files that were in this repository until 2026-12-01 (`mindfold-ai/Trellis`,
AGPL-3.0) have been removed; none of its code remains in the tree.

# Runtime dependencies with a feature of their own

Plico's dependencies are pinned in `src-tauri/Cargo.lock` and `pnpm-lock.yaml`, each under its
own license. Crates that a single feature is built on:

- **htmd** (HTML → Markdown for "Paste As", a Rust port of turndown.js) — Copyright 2024
  letmutex — Apache License 2.0. https://github.com/letmutex/htmd
  Pulls in **ego-tree** (ISC License) and **html5ever** (MIT OR Apache-2.0, already used by Tauri).
- **pulldown-cmark** (Markdown → formatted text for "Paste As") — Copyright 2015 Google Inc. and
  the pulldown-cmark authors — MIT License. https://github.com/pulldown-cmark/pulldown-cmark
- **syntect** (syntax coloring for "Paste As → Colored code" and code cards) — Copyright 2016
  Tristan Hume — MIT License. https://github.com/trishume/syntect
  Pulls in **fancy-regex** (MIT License) and **bincode** 1 (MIT License, unmaintained:
  RUSTSEC-2025-0141; only reads the grammar dump built into the app, never clipboard data).
- **two-face** (the grammars of `bat` packaged for syntect) — MIT OR Apache-2.0.
  https://codeberg.org/CosmicHarper/two-face
  Each embedded grammar keeps its own license; the full list is in the crate's
  `acknowledgements_full.md` and its `acknowledgement` module.
- **sqlformat** ("Paste As → Formatted SQL") — MIT OR Apache-2.0.
  https://github.com/shssoichiro/sqlformat-rs
- **quick-xml** ("Paste As → Indented XML") — MIT License. https://github.com/tafia/quick-xml
- **qrcodegen** (the QR code of a link, pasted as an image) — Copyright Project Nayuki — MIT License.
  https://github.com/nayuki/QR-Code-generator
