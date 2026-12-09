// Inserts sample colored pinboards (groups) into the app database for UI checks.
import { DatabaseSync } from "node:sqlite";

const db = new DatabaseSync(process.argv[2]);
const migrations = db
  .prepare("SELECT version, description FROM _sqlx_migrations ORDER BY version")
  .all();
console.log(
  "migrations:",
  migrations
    .map((m) => {
      return `${m.version}:${m.description}`;
    })
    .join(", "),
);
const hasColor = db
  .prepare(
    "SELECT COUNT(*) AS c FROM pragma_table_info('clipboard_groups') WHERE name = 'color'",
  )
  .get().c;
console.log("color column:", hasColor === 1);

const now = new Date().toISOString();
const insert = db.prepare(
  "INSERT OR REPLACE INTO clipboard_groups (id, name, icon, color, is_hidden, sort_order, created_at, updated_at) VALUES (?, ?, ?, ?, 0, ?, ?, ?)",
);
[
  ["t-lavoro", "Lavoro", "#0a84ff", 0],
  ["t-codice", "Snippet codice", "#32d74b", 1],
  ["t-link", "Link utili", "#ff9f0a", 2],
].forEach(([id, name, color, order]) => {
  insert.run(id, name, "i-lets-icons:folder", color, order, now, now);
});
console.log(
  "groups:",
  db
    .prepare("SELECT name, color FROM clipboard_groups ORDER BY sort_order")
    .all()
    .map((g) => {
      return `${g.name} ${g.color}`;
    })
    .join(" | "),
);
