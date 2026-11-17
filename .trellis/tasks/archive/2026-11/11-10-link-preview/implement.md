# Implement — link previews
1. Rust policy + html + sniffing with tests (no network). Commit.
2. Migration 0004, repository, fetch with limits, queue, trigger, sweep, setting. Tests with a local
   test server bound to 127.0.0.1 are refused by policy → test fetch via injected resolver/client.
   Commit.
3. Frontend card + setting + i18n. Commit.
4. Gates, signed build, hand check on macOS (public link, localhost link, setting off).
