// Measures copy -> stored latency.
// usage: node capture.mjs db    <path-to-clipboard.db> [n]   (Plico's database)
//        node capture.mjs files <path-to-payloads-dir> [n]  (an app that writes one file per item)
import { spawn } from "node:child_process";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";

const [mode, target, nArg] = process.argv.slice(2);
const N = Number(nArg ?? 10);
const sleep = (ms) => {
  return new Promise((r) => {
    return setTimeout(r, ms);
  });
};

// Long-lived PowerShell that sets the clipboard on request.
const ps = spawn("pwsh", ["-NoLogo", "-NoProfile", "-Command", "-"], {
  stdio: ["pipe", "pipe", "inherit"],
});
const lines = createInterface({ input: ps.stdout });
let waiter = null;
lines.on("line", (l) => {
  if (l.startsWith("OK") && waiter) {
    const w = waiter;
    waiter = null;
    w();
  }
});
const setClip = (text) => {
  return new Promise((resolve) => {
    waiter = resolve;
    ps.stdin.write(`Set-Clipboard -Value '${text}'; 'OK'\n`);
  });
};

let found;
if (mode === "db") {
  const { DatabaseSync } = await import("node:sqlite");
  const db = new DatabaseSync(target, { readOnly: true });
  const stmt = db.prepare(
    "SELECT 1 AS x FROM clipboard_items WHERE content = ? LIMIT 1",
  );
  found = (m) => {
    return !!stmt.get(m);
  };
} else {
  found = (m) => {
    // newest payload files only
    const files = readdirSync(target)
      .map((f) => {
        return { f, t: statSync(join(target, f)).mtimeMs };
      })
      .sort((a, b) => {
        return b.t - a.t;
      })
      .slice(0, 5);
    return files.some(({ f }) => {
      try {
        return readFileSync(join(target, f), "utf8").includes(m);
      } catch {
        return false;
      }
    });
  };
}

const results = [];
await setClip(`warmup-${Date.now()}`);
await sleep(1500);
for (let i = 0; i < N; i++) {
  const marker = `bench-${process.pid}-${i}-${Date.now()}`;
  await setClip(marker);
  const t0 = performance.now();
  let ms = null;
  while (performance.now() - t0 < 5000) {
    if (found(marker)) {
      ms = performance.now() - t0;
      break;
    }
    await sleep(5);
  }
  results.push(ms);
  console.log(`#${i} ${ms === null ? "MISSED (>5s)" : `${ms.toFixed(0)} ms`}`);
  await sleep(1200);
}
ps.stdin.end();
const ok = results
  .filter((x) => {
    return x !== null;
  })
  .sort((a, b) => {
    return a - b;
  });
const median = ok.length ? ok[Math.floor(ok.length / 2)] : null;
console.log(
  JSON.stringify({
    captured: ok.length,
    maxMs: ok.at(-1) && Math.round(ok.at(-1)),
    medianMs: median && Math.round(median),
    minMs: ok[0] && Math.round(ok[0]),
    mode,
    n: N,
  }),
);
process.exit(0);
