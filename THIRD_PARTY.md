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
