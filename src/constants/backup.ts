/**
 * Backup file extensions; must match `BACKUP_EXTENSION` / `LEGACY_BACKUP_EXTENSION` in
 * `src-tauri/src/backup/mod.rs`. Backups made before the rename keep the legacy extension and the
 * same format, so import accepts both.
 */
export const BACKUP_EXTENSION = "plicobak";

export const LEGACY_BACKUP_EXTENSION = "ecopastebak";
