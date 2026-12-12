// Command ACL: list every app command so Tauri generates an `allow-<command>`
// permission for each. Without this manifest, every registered command is
// callable from every window; with it, a window may call only the commands its
// capability grants (see capabilities/default.json and capabilities/quick.json).
// Keep this list in step with `generate_handler!` in src/lib.rs.
const COMMANDS: &[&str] = &[
    "get_snippets",
    "get_deleted",
    "purge_deleted",
    "create_snippet",
    "update_snippet",
    "rewrite_tag",
    "get_revisions",
    "delete_snippet",
    "set_favorite",
    "record_copy",
    "restore_snippet",
    "get_init_status",
    "initialize_new_db",
    "create_db_with_dialog",
    "use_existing_db_with_dialog",
    "get_database_path",
    "backup_database_with_dialog",
    "get_backups_dir",
    "backup_to_folder",
    "get_backup_settings",
    "set_backup_settings",
    "get_trash_retention_days",
    "set_trash_retention_days",
    "get_device_name",
    "set_device_name",
    "get_ai_settings",
    "set_ai_settings",
    "ai_request",
    "restore_from_backup_with_dialog",
    "open_backups_dir",
    "get_db_encryption",
    "set_db_encryption",
    "open_local_network_settings",
    "get_sync_server",
    "set_sync_server",
    "sync_now",
    "clear_remote_config",
    "get_all_for_sync",
    "apply_sync_records",
    "get_quick_capture_settings",
    "set_quick_capture_settings",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
