mod db;
mod timefmt;
mod validation;

use db::{Database, CreateSnippetInput, UpdateSnippetInput, Snippet, SnippetRevision, SyncRecord};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::State;

/// Holds the currently opened database, if any. It stays `None` until the user
/// completes first-run setup (create new / choose existing).
struct AppState {
    db: Option<Database>,
    /// Why the configured database couldn't be opened at startup (e.g. it's
    /// encrypted and its key is missing), shown in first-run setup.
    open_error: Option<String>,
}

/// A configured sync server. When present, the app works against this server
/// instead of the local database.
#[derive(Serialize, Deserialize, Default, Clone)]
struct RemoteConfig {
    url: String,
    token: String,
}

/// Persisted app configuration: the local database location and, optionally, a
/// sync server. Both can be set at once — the remote is what's *active*, and
/// clearing it falls back to the local database.
#[derive(Serialize, Deserialize)]
struct AppConfig {
    db_path: Option<String>,
    #[serde(default)]
    remote: Option<RemoteConfig>,
    /// Opt-in: write a snapshot into the backups folder on launch (at most once a
    /// day). Off by default.
    #[serde(default)]
    auto_backup: bool,
    /// How many snapshots to keep when pruning. 0 means "unset" → the default.
    #[serde(default)]
    backup_keep: u32,
    /// Minimum days between launch auto-backups. 0 = every launch; 1 = at most
    /// once a day (the original behaviour), 7 = weekly, etc. Only consulted when
    /// `auto_backup` is on.
    #[serde(default = "default_backup_interval")]
    backup_interval_days: u32,
    /// Whether the global quick-capture hotkey + tray shortcut are active. On by
    /// default (also for configs written before this field existed).
    #[serde(default = "default_true")]
    quick_capture_enabled: bool,
    /// The global hotkey accelerator (e.g. "CmdOrCtrl+Shift+V"). `None` → the
    /// built-in default.
    #[serde(default)]
    quick_capture_shortcut: Option<String>,
    /// Auto-purge Trash: on launch, blank the content of tombstones deleted more
    /// than this many days ago (keeping the tombstone for sync). 0 = off.
    #[serde(default)]
    trash_retention_days: u32,
    /// A friendly name for this install, stamped onto rows this device writes so
    /// other devices can see where an edit came from. Empty = unset.
    #[serde(default)]
    device_name: String,
    /// Optional AI assistant (BYO key). Base URL of an OpenAI-compatible chat
    /// completions API and the model name. Empty = use the built-in defaults. The
    /// API key itself lives in the OS keyring, never in this file.
    #[serde(default)]
    ai_base_url: String,
    #[serde(default)]
    ai_model: String,
}

// A hand-written Default (rather than derive) so a brand-new install — where
// load_config() falls back to Default — gets quick capture ON, matching the
// serde field default used for existing configs that predate the field.
impl Default for AppConfig {
    fn default() -> Self {
        Self {
            db_path: None,
            remote: None,
            auto_backup: false,
            backup_keep: 0,
            backup_interval_days: 1,
            quick_capture_enabled: true,
            quick_capture_shortcut: None,
            trash_retention_days: 0,
            device_name: String::new(),
            ai_base_url: String::new(),
            ai_model: String::new(),
        }
    }
}

/// Defaults for the optional AI assistant when the user hasn't overridden them.
/// An OpenAI-compatible endpoint, so it also works with local servers
/// (Ollama/LM Studio) and proxies by just changing the base URL.
const DEFAULT_AI_BASE_URL: &str = "https://api.openai.com/v1";
const DEFAULT_AI_MODEL: &str = "gpt-4o-mini";

fn default_true() -> bool {
    true
}

/// Default number of rotating snapshots to keep.
fn default_backup_keep() -> u32 {
    10
}

/// Default minimum days between launch auto-backups (once a day) — matches the
/// original hard-coded 24h behaviour for configs written before this field.
fn default_backup_interval() -> u32 {
    1
}

/// The built-in quick-capture hotkey when the user hasn't chosen one.
const DEFAULT_QUICK_SHORTCUT: &str = "CmdOrCtrl+Shift+V";

/// The effective quick-capture accelerator: the user's choice, or the default.
fn resolved_quick_shortcut(cfg: &AppConfig) -> String {
    cfg.quick_capture_shortcut
        .clone()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_QUICK_SHORTCUT.to_string())
}

/// Reported to the frontend on startup to decide whether to show first-run setup.
#[derive(Serialize)]
struct InitStatus {
    initialized: bool,
    db_path: Option<String>,
    open_error: Option<String>,
}

fn app_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("snipvault")
}

fn config_path() -> PathBuf {
    app_dir().join("config.json")
}

fn default_db_path() -> PathBuf {
    app_dir().join("snippets.db")
}

fn load_config() -> AppConfig {
    std::fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_config(cfg: &AppConfig) -> Result<(), String> {
    std::fs::create_dir_all(app_dir()).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(config_path(), json).map_err(|e| e.to_string())?;
    // Owner-only on Unix: the file can hold the sync token when no OS keyring is
    // available (the fallback in set_remote_config), so other local users
    // mustn't be able to read it. Windows profile dirs are already per-user.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(config_path(), std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Open a database at `path`, store it in state, and remember the path in config.
fn set_active_db(state: &State<Mutex<AppState>>, path: &Path) -> Result<String, String> {
    let db = open_database(path)?;
    // Carry the configured device name onto the freshly opened db so writes made
    // this session are stamped (matches what the startup path does).
    db.set_device(&load_config().device_name);
    let path_str = path.to_string_lossy().into_owned();
    {
        let mut s = state.lock().map_err(|e| e.to_string())?;
        s.db = Some(db);
        s.open_error = None;
    }
    // Preserve any other config (e.g. a saved sync server) by editing the
    // loaded config rather than overwriting it with a db_path-only value.
    let mut cfg = load_config();
    cfg.db_path = Some(path_str.clone());
    save_config(&cfg)?;
    Ok(path_str)
}

// ---- Database setup / management commands ---------------------------------

#[tauri::command]
fn get_init_status(state: State<Mutex<AppState>>) -> Result<InitStatus, String> {
    let s = state.lock().map_err(|e| e.to_string())?;
    Ok(InitStatus {
        initialized: s.db.is_some(),
        db_path: s.db.as_ref().map(|d| d.path().to_string_lossy().into_owned()),
        open_error: s.open_error.clone(),
    })
}

/// Create a brand-new database in the default location
/// (`<app data>/snipvault/snippets.db`).
#[tauri::command]
fn initialize_new_db(state: State<Mutex<AppState>>) -> Result<String, String> {
    set_active_db(&state, &default_db_path())
}

// ---- Native file dialogs ----------------------------------------------------
//
// Every command that reads or writes a user-chosen file opens the native dialog
// itself and uses only the path the user picked there. The webview never passes
// a filesystem path in, so script running in it (e.g. via an injected prompt)
// can't point backup/restore/open at an arbitrary file.

const DB_FILE_EXTENSIONS: &[&str] = &["db", "sqlite", "sqlite3"];

/// Run a blocking file dialog off the async runtime's worker (the blocking
/// dialog APIs must not run on the main thread) and return the chosen local
/// path, or `None` when the user cancelled.
async fn run_file_dialog<F>(show: F) -> Result<Option<PathBuf>, String>
where
    F: FnOnce() -> Option<tauri_plugin_dialog::FilePath> + Send + 'static,
{
    let picked = tauri::async_runtime::spawn_blocking(show)
        .await
        .map_err(|e| e.to_string())?;
    match picked {
        None => Ok(None),
        Some(fp) => fp.into_path().map(Some).map_err(|e| e.to_string()),
    }
}

/// Ask the user where to create a new database, then create and open it.
/// Returns the new path, or `None` if the user cancelled.
#[tauri::command]
async fn create_db_with_dialog(
    window: tauri::WebviewWindow,
    state: State<'_, Mutex<AppState>>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose where to save your new database")
        .set_file_name("snippets.db")
        .add_filter("SQLite database", DB_FILE_EXTENSIONS);
    let Some(path) = run_file_dialog(move || dialog.blocking_save_file()).await? else {
        return Ok(None);
    };
    set_active_db(&state, &path).map(Some)
}

/// Let the user pick an existing database file, then switch to it. Returns the
/// path now in use, or `None` if the user cancelled.
#[tauri::command]
async fn use_existing_db_with_dialog(
    window: tauri::WebviewWindow,
    state: State<'_, Mutex<AppState>>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Select a SnipVault database")
        .add_filter("SQLite database", DB_FILE_EXTENSIONS);
    let Some(path) = run_file_dialog(move || dialog.blocking_pick_file()).await? else {
        return Ok(None);
    };
    if !path.exists() {
        return Err(format!("File does not exist: {}", path.display()));
    }
    set_active_db(&state, &path).map(Some)
}

#[tauri::command]
fn get_database_path(state: State<Mutex<AppState>>) -> Result<Option<String>, String> {
    let s = state.lock().map_err(|e| e.to_string())?;
    Ok(s.db.as_ref().map(|d| d.path().to_string_lossy().into_owned()))
}

/// Write a consistent copy of the current database to `dest`.
fn backup_database_to(state: &State<Mutex<AppState>>, dest: &Path) -> Result<(), String> {
    let s = state.lock().map_err(|e| e.to_string())?;
    let db = s.db.as_ref().ok_or("Database not initialized")?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Refuse to back up onto the live database file. SQLite's online backup
    // would overwrite the source it is concurrently reading and corrupt the
    // only copy. Compare canonical paths so ".", symlinks, etc. can't sneak past;
    // fall back to the raw paths when the destination doesn't exist yet.
    let same_file = match (dest.canonicalize(), db.path().canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => dest == db.path(),
    };
    if same_file {
        return Err("Choose a different file — you can't back up onto the live database.".to_string());
    }
    db.backup_to(dest).map_err(|e| e.to_string())
}

/// Ask the user where to save a backup, then write it there. `suggested_name`
/// only pre-fills the file name (any directory part is dropped). Returns the
/// saved path, or `None` if the user cancelled.
#[tauri::command]
async fn backup_database_with_dialog(
    window: tauri::WebviewWindow,
    state: State<'_, Mutex<AppState>>,
    suggested_name: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let file_name = Path::new(&suggested_name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "snipvault-backup.db".to_string());
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Back up database")
        .set_file_name(file_name)
        .add_filter("SQLite database", &["db"]);
    let Some(dest) = run_file_dialog(move || dialog.blocking_save_file()).await? else {
        return Ok(None);
    };
    backup_database_to(&state, &dest)?;
    Ok(Some(dest.to_string_lossy().into_owned()))
}

// ---- Whole-database backup to a managed folder ----------------------------
//
// A stable, documented folder (`<app data>/snipvault/backups/`) that holds
// timestamped, consistent copies of the whole database — the kind external
// backup tools (Databasus, restic, Time Machine, a cloud-sync folder, cron) can
// safely watch. Each snapshot goes through SQLite's online backup API, so it's
// never a torn mid-write copy even in WAL mode.

fn backups_dir() -> PathBuf {
    app_dir().join("backups")
}

/// A filesystem-friendly local timestamp, e.g. `20260809-181245`. Sorts
/// lexically in chronological order, which the pruning below relies on.
fn backup_timestamp() -> String {
    timefmt::local_compact_now()
}

/// Whether a snapshot was written in the last 24 hours — used to throttle the
/// opt-in launch backup to at most once a day.
/// Whether a snapshot was written within the last `days` days. `days == 0` means
/// "no minimum interval" → always returns false so a backup is taken every launch.
fn backed_up_within_days(dir: &Path, days: u32) -> bool {
    if days == 0 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let now = std::time::SystemTime::now();
    let window = (days as u64) * 24 * 3600;
    entries.flatten().any(|e| {
        let is_snapshot = e
            .file_name()
            .to_str()
            .map(|n| n.starts_with("snipvault-") && n.ends_with(".db"))
            .unwrap_or(false);
        is_snapshot
            && e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .map(|age| age.as_secs() < window)
                .unwrap_or(false)
    })
}

/// Write a timestamped snapshot of `db` into the backups folder and prune to the
/// newest `keep`. Shared by the manual command and the launch auto-backup.
fn write_snapshot(db: &Database, keep: u32) -> Result<PathBuf, String> {
    let dir = backups_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(format!("snipvault-{}.db", backup_timestamp()));
    db.backup_to(&dest).map_err(|e| e.to_string())?;
    prune_backups(&dir, keep.max(1) as usize);
    Ok(dest)
}

/// Keep only the newest `keep` snapshots in `dir`, deleting older ones. Names
/// sort chronologically, so ascending order puts the oldest first.
fn prune_backups(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("snipvault-") && n.ends_with(".db"))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    if files.len() > keep {
        let excess = files.len() - keep;
        for old in files.into_iter().take(excess) {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// The managed backups folder path (created if missing) — shown in Settings so
/// the user knows where to point an external backup tool.
#[tauri::command]
fn get_backups_dir() -> Result<String, String> {
    let dir = backups_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

/// Write a timestamped, consistent snapshot of the whole database into the
/// managed backups folder, then prune to the newest `keep` (default 10).
/// Returns the path written.
#[tauri::command]
fn backup_to_folder(state: State<Mutex<AppState>>, keep: Option<u32>) -> Result<String, String> {
    let s = state.lock().map_err(|e| e.to_string())?;
    let db = s.db.as_ref().ok_or("Database not initialized")?;
    let keep = keep.unwrap_or_else(default_backup_keep);
    let dest = write_snapshot(db, keep)?;
    Ok(dest.to_string_lossy().into_owned())
}

/// The opt-in automatic-backup settings, for the Settings UI.
#[derive(Serialize)]
struct BackupSettings {
    auto_backup: bool,
    keep: u32,
    interval_days: u32,
}

#[tauri::command]
fn get_backup_settings() -> BackupSettings {
    let cfg = load_config();
    BackupSettings {
        auto_backup: cfg.auto_backup,
        keep: if cfg.backup_keep == 0 {
            default_backup_keep()
        } else {
            cfg.backup_keep
        },
        interval_days: cfg.backup_interval_days,
    }
}

/// Enable/disable the launch auto-backup, set how many snapshots to keep, and how
/// often to take one (`interval_days`: 0 = every launch, 1 = daily, 7 = weekly…).
#[tauri::command]
fn set_backup_settings(
    auto_backup: bool,
    keep: Option<u32>,
    interval_days: Option<u32>,
) -> Result<(), String> {
    let mut cfg = load_config();
    cfg.auto_backup = auto_backup;
    cfg.backup_keep = match keep {
        Some(k) => k.max(1),
        None if cfg.backup_keep == 0 => default_backup_keep(),
        None => cfg.backup_keep,
    };
    if let Some(d) = interval_days {
        cfg.backup_interval_days = d;
    }
    save_config(&cfg)
}

/// The Trash auto-purge retention, in days (0 = off/keep forever).
#[tauri::command]
fn get_trash_retention_days() -> u32 {
    load_config().trash_retention_days
}

/// Set the Trash auto-purge retention (days; 0 = off). Applies on the next
/// launch; also runs once now so the change takes effect immediately.
#[tauri::command]
fn set_trash_retention_days(
    state: State<Mutex<AppState>>,
    days: u32,
) -> Result<(), String> {
    let mut cfg = load_config();
    cfg.trash_retention_days = days;
    save_config(&cfg)?;
    if days > 0 {
        let s = state.lock().map_err(|e| e.to_string())?;
        if let Some(db) = s.db.as_ref() {
            let _ = db.purge_deleted_older_than(days as i64);
        }
    }
    Ok(())
}

/// This install's device name (stamped onto rows it writes; "" = unset).
#[tauri::command]
fn get_device_name() -> String {
    load_config().device_name
}

/// Set this install's device name. Persists it and applies it to the live
/// database so subsequent writes are stamped without a restart.
#[tauri::command]
fn set_device_name(state: State<Mutex<AppState>>, name: String) -> Result<(), String> {
    let cleaned: String = name.trim().chars().take(64).collect();
    let mut cfg = load_config();
    cfg.device_name = cleaned.clone();
    save_config(&cfg)?;
    let s = state.lock().map_err(|e| e.to_string())?;
    if let Some(db) = s.db.as_ref() {
        db.set_device(&cleaned);
    }
    Ok(())
}

/// Replace the current library with the backup file at `src`. The file is
/// validated as a SnipVault database first, so an unrelated or corrupt file
/// can't clobber the live data. Uses SQLite's online restore API, so open
/// connections keep working.
fn restore_database_from(state: &State<Mutex<AppState>>, src: &Path) -> Result<(), String> {
    let s = state.lock().map_err(|e| e.to_string())?;
    let db = s.db.as_ref().ok_or("Database not initialized")?;
    // Don't restore the live file onto itself.
    let same_file = match (src.canonicalize(), db.path().canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => src == db.path(),
    };
    if same_file {
        return Err("That's the current database, not a backup.".to_string());
    }
    let src_key = backup_key_for(src)?;
    db.restore_from(src, src_key.as_deref()).map_err(|e| e.to_string())
}

/// The key needed to read the database file at `path`: `None` for a plain
/// file, this device's database key for an encrypted one.
fn backup_key_for(path: &Path) -> Result<Option<String>, String> {
    if !db::is_encrypted_file(path) {
        return Ok(None);
    }
    read_db_key().map(Some).ok_or_else(|| {
        "That file is encrypted, and its key isn't in this device's keychain. Encrypted \
         libraries and backups can only be opened on the device that encrypted them."
            .to_string()
    })
}

/// Let the user pick a backup file, confirm the replacement in a native dialog,
/// then restore from it. Returns whether a restore happened (`false` when the
/// user cancelled either dialog).
#[tauri::command]
async fn restore_from_backup_with_dialog(
    window: tauri::WebviewWindow,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let picker = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Restore from a backup")
        .set_directory(backups_dir())
        .add_filter("SQLite database", DB_FILE_EXTENSIONS);
    let Some(src) = run_file_dialog(move || picker.blocking_pick_file()).await? else {
        return Ok(false);
    };
    if !src.exists() {
        return Err(format!("File does not exist: {}", src.display()));
    }
    let src_key = backup_key_for(&src)?;
    if !db::looks_like_snipvault_db_with_key(&src, src_key.as_deref()) {
        return Err(
            "That file doesn't look like a SnipVault database — restore cancelled.".to_string(),
        );
    }

    let confirm = window
        .dialog()
        .message(
            "Restore from this backup? It will replace your current library with the \
             contents of the backup. This can't be undone.",
        )
        .title("Restore from backup")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Restore".to_string(),
            "Cancel".to_string(),
        ))
        .parent(&window);
    let confirmed = tauri::async_runtime::spawn_blocking(move || confirm.blocking_show())
        .await
        .map_err(|e| e.to_string())?;
    if !confirmed {
        return Ok(false);
    }
    restore_database_from(&state, &src)?;
    Ok(true)
}

/// Open the managed backups folder in the OS file manager, so the user can grab
/// a snapshot or point a backup tool at it.
#[tauri::command]
fn open_backups_dir() -> Result<(), String> {
    let dir = backups_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(target_os = "linux")]
    let program = "xdg-open";
    std::process::Command::new(program)
        .arg(dir.as_os_str())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ---- Database encryption at rest ------------------------------------------
//
// Optional SQLCipher encryption of the local library. The key is 32 random
// bytes kept in the OS keyring (never in config.json or the webview), so the
// user never types a password: the file, its backups and any copy of them are
// unreadable without this device's keyring. Turning encryption off keeps the
// key, so encrypted backups made earlier can still be restored.
const DB_KEY_ACCOUNT: &str = "db-key";

fn db_key_entry() -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, DB_KEY_ACCOUNT).ok()
}

fn read_db_key() -> Option<String> {
    db_key_entry()
        .and_then(|e| e.get_password().ok())
        .filter(|k| db::is_valid_key(k))
}

/// This device's database key, creating and storing one on first use. Fails
/// when no OS keyring is available: there is no fallback, since a key stored
/// next to the database would protect nothing.
fn get_or_create_db_key() -> Result<String, String> {
    if let Some(key) = read_db_key() {
        return Ok(key);
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    let key: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let stored = db_key_entry()
        .map(|e| e.set_password(&key).is_ok())
        .unwrap_or(false);
    // Read it back: only a key that is really retrievable may encrypt the file.
    if !stored || read_db_key().as_deref() != Some(key.as_str()) {
        return Err(
            "Couldn't store the encryption key in the system keychain, so the library \
             was left unencrypted."
                .to_string(),
        );
    }
    Ok(key)
}

/// Open the database at `path`, unlocking it with this device's key when the
/// file is encrypted.
fn open_database(path: &Path) -> Result<Database, String> {
    if db::is_encrypted_file(path) {
        let key = read_db_key().ok_or_else(|| {
            format!(
                "{} is encrypted, but its key isn't in this device's keychain. Open it on \
                 the device that encrypted it, or choose another library.",
                path.display()
            )
        })?;
        Database::open_with_key(path, Some(&key)).map_err(|e| e.to_string())
    } else {
        Database::open(path).map_err(|e| e.to_string())
    }
}

#[derive(Serialize)]
struct DbEncryption {
    encrypted: bool,
}

#[tauri::command]
fn get_db_encryption(state: State<Mutex<AppState>>) -> Result<DbEncryption, String> {
    let s = state.lock().map_err(|e| e.to_string())?;
    let db = s.db.as_ref().ok_or("Database not initialized")?;
    Ok(DbEncryption {
        encrypted: db.is_encrypted(),
    })
}

/// Encrypt or decrypt the open library in place.
#[tauri::command]
fn set_db_encryption(state: State<Mutex<AppState>>, enabled: bool) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    let db = s.db.take().ok_or("Database not initialized")?;
    if db.is_encrypted() == enabled {
        s.db = Some(db);
        return Ok(());
    }
    let new_key = if enabled {
        match get_or_create_db_key() {
            Ok(k) => Some(k),
            Err(e) => {
                s.db = Some(db);
                return Err(e);
            }
        }
    } else {
        None
    };
    let device = load_config().device_name;
    let (db, result) = convert_database(db, new_key.as_deref());
    if let Some(db) = &db {
        db.set_device(&device);
    }
    s.db = db;
    result
}

/// Re-encrypt the library file with `new_key` (`None` = plain). The data is
/// copied into a temporary file with the new encryption and checked, then
/// swapped in for the original. Returns the database now in use: the converted
/// one on success, the reopened original on failure (`None` only if even that
/// can't be opened; the original file is still put back).
fn convert_database(db: Database, new_key: Option<&str>) -> (Option<Database>, Result<(), String>) {
    let path = db.path().to_path_buf();
    let old_key = db.key().map(str::to_string);
    let tmp = db::sibling_temp_path(&path, "encrypt");
    let previous = db::sibling_temp_path(&path, "previous");
    db::remove_db_files(&tmp);
    db::remove_db_files(&previous);

    let copied = db
        .export_to(&tmp, new_key)
        .map_err(|e| e.to_string())
        .and_then(|()| {
            let fresh = Database::open_with_key(&tmp, new_key).map_err(|e| e.to_string())?;
            let (copy, original) = (
                fresh.count_all().map_err(|e| e.to_string())?,
                db.count_all().map_err(|e| e.to_string())?,
            );
            if copy != original {
                return Err("the converted copy doesn't match the library".to_string());
            }
            Ok(())
        });
    if let Err(e) = copied {
        db::remove_db_files(&tmp);
        return (Some(db), Err(format!("Couldn't convert the library: {e}")));
    }

    // Close the live connection so the file can be replaced (SQLite folds the
    // WAL back into the file on close).
    drop(db);
    let reopen = || Database::open_with_key(&path, old_key.as_deref()).ok();

    if let Err(e) = std::fs::rename(&path, &previous) {
        db::remove_db_files(&tmp);
        return (reopen(), Err(format!("Couldn't replace the library file: {e}")));
    }
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::rename(&previous, &path);
        db::remove_db_files(&tmp);
        return (reopen(), Err(format!("Couldn't replace the library file: {e}")));
    }
    match Database::open_with_key(&path, new_key) {
        Ok(db) => {
            // The old copy (plain, when encrypting) is no longer needed.
            db::remove_db_files(&previous);
            (Some(db), Ok(()))
        }
        Err(e) => {
            db::remove_db_files(&path);
            let _ = std::fs::rename(&previous, &path);
            (reopen(), Err(format!("Couldn't open the converted library: {e}")))
        }
    }
}

/// The System Settings pane for Local Network privacy (macOS 15+). Fixed here,
/// never taken from the frontend, so the command can't open arbitrary URLs.
#[cfg(target_os = "macos")]
const LOCAL_NETWORK_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork";

/// Open System Settings → Privacy & Security → Local Network, so a user whose
/// sync fails with `os error 65` can re-grant access in one click.
#[tauri::command]
fn open_local_network_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(LOCAL_NETWORK_SETTINGS_URL)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Local Network settings exist only on macOS.".to_string())
    }
}

// ---- Sync server (remote) configuration -----------------------------------

// The sync token is a secret, so it's kept in the OS credential store (Windows
// Credential Manager / macOS Keychain / Linux Secret Service) rather than in the
// plaintext config.json. `config.json` holds only the server URL. When the OS
// store is unavailable (e.g. a headless Linux box with no Secret Service), the
// token falls back to config.json so sync still works — just less privately.
const KEYRING_SERVICE: &str = "snipvault";
const KEYRING_ACCOUNT: &str = "sync-token";

fn keyring_entry() -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT).ok()
}

/// Store the token in the OS credential store. Returns true on success; false if
/// no store is available (caller then falls back to config.json).
fn store_token_in_keyring(token: &str) -> bool {
    keyring_entry()
        .map(|e| e.set_password(token).is_ok())
        .unwrap_or(false)
}

/// Read the token from the OS credential store, if one is set there. `None` for
/// "not set" (Error::NoEntry) or "no store available".
fn read_token_from_keyring() -> Option<String> {
    keyring_entry().and_then(|e| e.get_password().ok())
}

fn delete_token_from_keyring() {
    if let Some(entry) = keyring_entry() {
        // Ignore "nothing to delete"; the goal is just that no token remains.
        let _ = entry.delete_credential();
    }
}

// The AI assistant's API key lives in the OS keyring too (never in config.json),
// under its own account so it's independent of the sync token.
const AI_KEYRING_ACCOUNT: &str = "ai-key";

fn ai_keyring_entry() -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, AI_KEYRING_ACCOUNT).ok()
}

fn store_ai_key_in_keyring(key: &str) -> bool {
    ai_keyring_entry()
        .map(|e| e.set_password(key).is_ok())
        .unwrap_or(false)
}

fn read_ai_key_from_keyring() -> Option<String> {
    ai_keyring_entry().and_then(|e| e.get_password().ok())
}

fn delete_ai_key_from_keyring() {
    if let Some(entry) = ai_keyring_entry() {
        let _ = entry.delete_credential();
    }
}

/// AI assistant settings for the UI. Never returns the key itself — only whether
/// one is set — so the key stays in the keyring.
#[derive(Serialize)]
struct AiSettings {
    base_url: String,
    model: String,
    has_key: bool,
}

#[tauri::command]
fn get_ai_settings() -> AiSettings {
    let cfg = load_config();
    AiSettings {
        base_url: if cfg.ai_base_url.is_empty() {
            DEFAULT_AI_BASE_URL.to_string()
        } else {
            cfg.ai_base_url
        },
        model: if cfg.ai_model.is_empty() {
            DEFAULT_AI_MODEL.to_string()
        } else {
            cfg.ai_model
        },
        has_key: read_ai_key_from_keyring()
            .map(|k| !k.is_empty())
            .unwrap_or(false),
    }
}

/// Save the AI endpoint/model, and the key (to the keyring). `api_key = None`
/// leaves the stored key unchanged (so saving url/model doesn't wipe it); an
/// empty string clears it.
#[tauri::command]
fn set_ai_settings(
    base_url: String,
    model: String,
    api_key: Option<String>,
) -> Result<(), String> {
    let base_url = base_url.trim().trim_end_matches('/').to_string();
    // Refuse an endpoint the key mustn't be sent to (public http://) up front,
    // rather than failing later on every request.
    if !base_url.is_empty() {
        validation::ai_endpoint_allows_key(&base_url)?;
    }
    let mut cfg = load_config();
    cfg.ai_base_url = base_url;
    cfg.ai_model = model.trim().to_string();
    save_config(&cfg)?;
    if let Some(key) = api_key {
        let key = key.trim();
        if key.is_empty() {
            delete_ai_key_from_keyring();
        } else {
            store_ai_key_in_keyring(key);
        }
    }
    Ok(())
}

/// The AI provider's reply: HTTP status plus the parsed JSON body (`None` when
/// the body isn't JSON). The webview builds the request body and interprets the
/// reply (lib/ai.ts); only this command ever touches the API key.
#[derive(Serialize)]
struct AiResponse {
    status: u16,
    json: Option<serde_json::Value>,
}

/// Send a chat-completions request to the configured AI endpoint. The key is
/// read from the OS keyring and attached here, so it never reaches the webview,
/// and it is only ever sent to an endpoint `ai_endpoint_allows_key` accepts.
#[tauri::command]
async fn ai_request(body: serde_json::Value) -> Result<AiResponse, String> {
    use std::time::Duration;
    use tauri_plugin_http::reqwest;

    let cfg = load_config();
    let base = if cfg.ai_base_url.is_empty() {
        DEFAULT_AI_BASE_URL.to_string()
    } else {
        cfg.ai_base_url
    };
    validation::ai_endpoint_allows_key(&base)?;
    let key = read_ai_key_from_keyring()
        .filter(|k| !k.is_empty())
        .ok_or("Add an AI provider key in Settings → AI assistant first.")?;
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let payload = serde_json::to_vec(&body).map_err(|e| e.to_string())?;

    // No redirects: a redirect could carry the Authorization header to a host
    // (or scheme) the endpoint check never saw.
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let res = client
        .post(&url)
        .header("Content-Type", "application/json")
        .bearer_auth(key)
        .body(payload)
        .send()
        .await
        .map_err(|_| "Couldn't reach the AI provider. Check the endpoint URL.".to_string())?;
    let status = res.status().as_u16();
    let bytes = res.bytes().await.map_err(|e| e.to_string())?;
    Ok(AiResponse {
        status,
        json: serde_json::from_slice(&bytes).ok(),
    })
}

/// The saved sync server (URL and token), if any. Internal: the token never
/// leaves the Rust side. A legacy plaintext token found in config.json is
/// migrated into the OS store on read and blanked in the file.
fn load_remote_config() -> Option<RemoteConfig> {
    let mut remote = load_config().remote?;

    if let Some(token) = read_token_from_keyring() {
        // Normal path: the secret lives in the OS store.
        remote.token = token;
    } else if !remote.token.is_empty() && store_token_in_keyring(&remote.token) {
        // Legacy config with a plaintext token: migrate it into the OS store and
        // blank the file copy. If the store is unavailable, leave it in the file
        // so sync keeps working. Re-load and edit in place so other fields
        // (db_path, backup settings) are preserved.
        let mut migrated = load_config();
        migrated.remote = Some(RemoteConfig {
            url: remote.url.clone(),
            token: String::new(),
        });
        let _ = save_config(&migrated);
    }
    Some(remote)
}

/// The sync server as the UI sees it: the URL only, never the token.
#[derive(Serialize)]
struct SyncServerInfo {
    url: String,
}

#[tauri::command]
fn get_sync_server() -> Option<SyncServerInfo> {
    load_remote_config().map(|r| SyncServerInfo { url: r.url })
}

/// Explain why a sync-server request failed, step by step: DNS lookup, a raw TCP
/// connect to each resolved address, then the HTTP request with its full error
/// chain. The HTTP plugin's own error is just "error sending request for url",
/// which hides the cause (e.g. a macOS Local Network denial shows up here as
/// "No route to host"). Returns a single human-readable line; never fails.
async fn diagnose_connection(url: String) -> String {
    use std::error::Error as _;
    use std::net::{TcpStream, ToSocketAddrs};
    use std::time::Duration;

    let parsed = match tauri::Url::parse(&url) {
        Ok(u) => u,
        Err(e) => return format!("invalid URL: {e}"),
    };
    let host = parsed.host_str().unwrap_or_default().to_string();
    let port = parsed.port_or_known_default().unwrap_or(80);

    // DNS + TCP are blocking std calls; keep them off the async runtime threads.
    let net = tauri::async_runtime::spawn_blocking(move || {
        let addrs: Vec<_> = match (host.as_str(), port).to_socket_addrs() {
            Ok(a) => a.collect(),
            Err(e) => return vec![format!("DNS {host}: {e}")],
        };
        if addrs.is_empty() {
            return vec![format!("DNS {host}: no addresses")];
        }
        addrs
            .iter()
            .map(|addr| match TcpStream::connect_timeout(addr, Duration::from_secs(5)) {
                Ok(_) => format!("TCP {addr}: ok"),
                Err(e) => format!("TCP {addr}: {e}"),
            })
            .collect()
    })
    .await
    .unwrap_or_else(|e| vec![format!("diagnostic task failed: {e}")]);

    let http = match tauri_plugin_http::reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(client) => match client.get(&url).send().await {
            Ok(res) => format!("HTTP: {}", res.status()),
            Err(e) => {
                let mut chain = format!("HTTP: {e}");
                let mut source = e.source();
                while let Some(cause) = source {
                    chain.push_str(&format!(": {cause}"));
                    source = cause.source();
                }
                chain
            }
        },
        Err(e) => format!("HTTP client: {e}"),
    };

    let mut parts = net;
    parts.push(http);
    parts.join(" · ")
}

/// HTTP client for the sync server. Redirects are not followed: one could carry
/// the bearer token to another host or downgrade it to plain http.
fn sync_http_client() -> Result<tauri_plugin_http::reqwest::Client, String> {
    tauri_plugin_http::reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .redirect(tauri_plugin_http::reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

/// A friendly message for a failed request, with the step-by-step network
/// diagnosis (DNS → TCP → HTTP error chain) appended so failures such as a
/// macOS Local Network denial or a TLS problem are actionable.
async fn network_failure(message: &str, url: &str) -> String {
    let diagnosis = diagnose_connection(url.to_string()).await;
    match local_network_hint(&diagnosis, cfg!(target_os = "macos")) {
        Some(hint) => format!("{message} {hint} ({diagnosis})"),
        None => format!("{message} ({diagnosis})"),
    }
}

/// What to do when macOS's Local Network privacy control blocks the app.
///
/// On macOS the denial surfaces as `No route to host (os error 65)` at the TCP
/// step, even though other apps on the same Mac reach the server. The app is
/// identified by its code signature, so after an update the system can keep a
/// stale grant: the toggle looks on but no longer applies to this build.
fn local_network_hint(diagnosis: &str, is_macos: bool) -> Option<&'static str> {
    if is_macos && diagnosis.contains("os error 65") {
        Some(
            "macOS is blocking SnipVault from your local network. Open System Settings → \
             Privacy & Security → Local Network, switch SnipVault off and on again, then \
             restart SnipVault and retry.",
        )
    } else {
        None
    }
}

/// Map a non-success status from the sync server to a user-facing error.
fn sync_status_error(res: &tauri_plugin_http::reqwest::Response, fallback: &str) -> String {
    let status = res.status();
    if status.as_u16() == 401 {
        return "Server rejected the token.".to_string();
    }
    if status.is_redirection() {
        if let Some(loc) = res.headers().get("location").and_then(|v| v.to_str().ok()) {
            return format!("The server redirected to {loc} — use that address instead.");
        }
    }
    format!("{fallback} (HTTP {}).", status.as_u16())
}

/// Verify a sync server is reachable and accepts the token, then save it (the
/// token to the OS credential store; config.json gets the URL, and the token
/// only as a fallback when no store is available). Snippet reads/writes stay
/// local; this only enables syncing.
#[tauri::command]
async fn set_sync_server(url: String, token: String) -> Result<(), String> {
    let url = url.trim().trim_end_matches('/').to_string();
    if url.is_empty() {
        return Err("Enter a server URL.".to_string());
    }
    let health = format!("{url}/api/health");
    let res = match sync_http_client()?.get(&health).bearer_auth(&token).send().await {
        Ok(res) => res,
        Err(_) => {
            return Err(network_failure(
                "Couldn't reach the server. Check the URL and that it's running.",
                &health,
            )
            .await)
        }
    };
    if !res.status().is_success() {
        return Err(sync_status_error(&res, "Server error"));
    }

    let stored = store_token_in_keyring(&token);
    let mut cfg = load_config();
    cfg.remote = Some(RemoteConfig {
        url,
        // Blank the file copy when the secret is safely in the OS store; keep it
        // only as a fallback when no store is available.
        token: if stored { String::new() } else { token },
    });
    save_config(&cfg)
}

/// Result of a sync round trip.
#[derive(Serialize)]
struct SyncResult {
    /// How many local rows the incoming server data inserted or updated.
    applied: i64,
    /// How many of those overwrote a diverging local edit (prior version kept
    /// in that prompt's history).
    conflicts: i64,
    /// Live (non-deleted) snippets after the sync.
    total: usize,
}

#[derive(Deserialize)]
struct SyncResponse {
    records: Vec<SyncRecord>,
}

/// Reconcile the local library with the configured sync server in one round
/// trip: push every local record (tombstones included), receive the server's
/// merged set, and apply it locally (newest edit wins per snippet). The token
/// is attached here and never exposed to the webview.
#[tauri::command]
async fn sync_now(state: State<'_, Mutex<AppState>>) -> Result<SyncResult, String> {
    let remote = load_remote_config().ok_or("No sync server configured.")?;
    let local = {
        let s = state.lock().map_err(|e| e.to_string())?;
        let db = s.db.as_ref().ok_or("Database not initialized")?;
        db.get_all_for_sync().map_err(|e| e.to_string())?
    };
    let payload = serde_json::to_vec(&serde_json::json!({ "records": local }))
        .map_err(|e| e.to_string())?;

    let endpoint = format!("{}/api/sync", remote.url);
    let res = match sync_http_client()?
        .post(&endpoint)
        .header("Content-Type", "application/json")
        .bearer_auth(&remote.token)
        .body(payload)
        .send()
        .await
    {
        Ok(res) => res,
        Err(_) => return Err(network_failure("Couldn't reach the sync server.", &endpoint).await),
    };
    if !res.status().is_success() {
        return Err(sync_status_error(&res, "Sync failed"));
    }
    let bytes = res.bytes().await.map_err(|e| e.to_string())?;
    let body: SyncResponse = serde_json::from_slice(&bytes)
        .map_err(|_| "The sync server returned an unreadable response.".to_string())?;

    // Clamp every record the server hands back before it touches the local DB,
    // mirroring the server's own ingress normalization (a hostile or MITM'd
    // server is otherwise trusted here).
    let records: Vec<SyncRecord> = body
        .records
        .into_iter()
        .map(validation::sanitize_sync_record)
        .collect();
    let total = records.iter().filter(|r| !r.deleted).count();
    let s = state.lock().map_err(|e| e.to_string())?;
    let db = s.db.as_ref().ok_or("Database not initialized")?;
    let (applied, conflicts) = db.apply_sync_records(records).map_err(|e| e.to_string())?;
    Ok(SyncResult {
        applied,
        conflicts,
        total,
    })
}

/// Forget the sync server and return to local mode. Removes both the OS-store
/// token and the config entry.
#[tauri::command]
fn clear_remote_config() -> Result<(), String> {
    delete_token_from_keyring();
    let mut cfg = load_config();
    cfg.remote = None;
    save_config(&cfg)
}

// ---- Snippet CRUD commands ------------------------------------------------

#[tauri::command]
fn get_snippets(
    state: State<Mutex<AppState>>,
    search: Option<String>,
    language: Option<String>,
    tag: Option<String>,
    search_mode: Option<String>,
    sort: Option<String>,
) -> Result<Vec<Snippet>, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.get_all_snippets(
        search.as_deref(),
        language.as_deref(),
        tag.as_deref(),
        search_mode.as_deref(),
        sort.as_deref(),
    ).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_deleted(state: State<Mutex<AppState>>) -> Result<Vec<Snippet>, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.get_deleted().map_err(|e| e.to_string())
}

/// Empty the Trash — blank every tombstone's content (keeping the tombstone for
/// sync). Returns how many were purged.
#[tauri::command]
fn purge_deleted(state: State<Mutex<AppState>>) -> Result<i64, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.purge_deleted().map_err(|e| e.to_string())
}

/// Rename, merge, or delete a tag library-wide. `to = None` deletes it; renaming
/// onto an existing tag merges them. Returns how many rows changed.
#[tauri::command]
fn rewrite_tag(
    state: State<Mutex<AppState>>,
    from: String,
    to: Option<String>,
) -> Result<i64, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.rewrite_tag(&from, to.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_snippet(state: State<Mutex<AppState>>, input: CreateSnippetInput) -> Result<Snippet, String> {
    let input = validation::sanitize_create(input)?;
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.create_snippet(input).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_snippet(state: State<Mutex<AppState>>, id: i64, input: UpdateSnippetInput) -> Result<Option<Snippet>, String> {
    let input = validation::sanitize_update(input)?;
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.update_snippet(id, input).map_err(|e| e.to_string())
}

/// Past versions of a snippet (by its stable `uuid`), newest first. Local-only.
#[tauri::command]
fn get_revisions(state: State<Mutex<AppState>>, uuid: String) -> Result<Vec<SnippetRevision>, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.get_revisions(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_snippet(state: State<Mutex<AppState>>, id: i64) -> Result<bool, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.delete_snippet(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_favorite(state: State<Mutex<AppState>>, id: i64, favorite: bool) -> Result<Option<Snippet>, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.set_favorite(id, favorite).map_err(|e| e.to_string())
}

#[tauri::command]
fn record_copy(state: State<Mutex<AppState>>, id: i64) -> Result<Option<Snippet>, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.record_copy(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn restore_snippet(state: State<Mutex<AppState>>, snippet: Snippet) -> Result<Snippet, String> {
    let snippet = validation::sanitize_restore(snippet)?;
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.restore_snippet(snippet).map_err(|e| e.to_string())
}

// ---- Sync commands --------------------------------------------------------

/// Read the entire local library (including tombstones) to push to the server.
#[tauri::command]
fn get_all_for_sync(state: State<Mutex<AppState>>) -> Result<Vec<SyncRecord>, String> {
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    db.get_all_for_sync().map_err(|e| e.to_string())
}

/// How a sync-apply turned out: how many local rows changed, and how many of
/// those overwrote a diverging local edit (a conflict), whose prior version was
/// saved to history so nothing is lost.
#[derive(Serialize)]
struct ApplyResult {
    applied: i64,
    conflicts: i64,
}

/// Merge the server's records back into the local library (newest edit wins).
/// Returns how many local rows were inserted or updated, and how many conflicts
/// were preserved to history.
#[tauri::command]
fn apply_sync_records(
    state: State<Mutex<AppState>>,
    records: Vec<SyncRecord>,
) -> Result<ApplyResult, String> {
    // Clamp every record the server hands back before it touches the local DB,
    // mirroring the server's own ingress normalization. A hostile/MITM'd server
    // is otherwise trusted here, so this bounds field sizes and rejects bogus
    // timestamps that would corrupt the newest-wins merge.
    let records: Vec<SyncRecord> = records
        .into_iter()
        .map(validation::sanitize_sync_record)
        .collect();
    let state = state.lock().map_err(|e| e.to_string())?;
    let db = state.db.as_ref().ok_or("Database not initialized")?;
    let (applied, conflicts) = db.apply_sync_records(records).map_err(|e| e.to_string())?;
    Ok(ApplyResult { applied, conflicts })
}

// ---- Quick capture: tray, global hotkey, and the pop-up window ------------
//
// A background presence (system tray) plus a global hotkey that summons a small
// always-on-top "quick capture" window — paste-and-save a prompt, or fuzzy-find
// and copy one, without switching to the full app. The window is a second
// webview that loads the same frontend bundle and branches on its window label
// (`quick`). Desktop-only; the whole surface is `#[cfg(desktop)]`.

/// The quick-capture settings surfaced to the Settings UI.
#[derive(Serialize)]
struct QuickCaptureSettings {
    enabled: bool,
    shortcut: String,
    default_shortcut: String,
}

fn quick_capture_settings(cfg: &AppConfig) -> QuickCaptureSettings {
    QuickCaptureSettings {
        enabled: cfg.quick_capture_enabled,
        shortcut: resolved_quick_shortcut(cfg),
        default_shortcut: DEFAULT_QUICK_SHORTCUT.to_string(),
    }
}

#[tauri::command]
fn get_quick_capture_settings() -> QuickCaptureSettings {
    quick_capture_settings(&load_config())
}

/// Enable/disable quick capture and set the global hotkey. The new hotkey is
/// registered *before* the settings are saved, so an invalid accelerator is
/// reported and nothing is persisted. Returns the resolved settings.
#[tauri::command]
fn set_quick_capture_settings(
    app: tauri::AppHandle,
    enabled: bool,
    shortcut: Option<String>,
) -> Result<QuickCaptureSettings, String> {
    let mut cfg = load_config();
    cfg.quick_capture_enabled = enabled;
    cfg.quick_capture_shortcut = shortcut
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let resolved = resolved_quick_shortcut(&cfg);

    #[cfg(desktop)]
    apply_global_shortcut(&app, enabled, &resolved)?;
    #[cfg(not(desktop))]
    let _ = &app;

    save_config(&cfg)?;
    Ok(quick_capture_settings(&cfg))
}

/// Register (or clear) the quick-capture global hotkey. Always clears the
/// previous registration first so switching hotkeys doesn't leave a stale one.
#[cfg(desktop)]
fn apply_global_shortcut(
    app: &tauri::AppHandle,
    enabled: bool,
    shortcut: &str,
) -> Result<(), String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if enabled {
        gs.register(shortcut)
            .map_err(|e| format!("Couldn't register the shortcut \"{shortcut}\": {e}"))?;
    }
    Ok(())
}

/// Get the quick-capture window, creating it (hidden) on first use. It loads the
/// same bundle as the main window; the frontend branches on the `quick` label.
#[cfg(desktop)]
fn quick_window(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("quick") {
        return Ok(w);
    }
    tauri::WebviewWindowBuilder::new(
        app,
        "quick",
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("Quick capture — SnipVault")
    .inner_size(640.0, 460.0)
    .min_inner_size(460.0, 320.0)
    .always_on_top(true)
    .center()
    .skip_taskbar(true)
    .visible(false)
    .build()
}

/// Show + focus the quick-capture window.
#[cfg(desktop)]
fn show_quick_window(app: &tauri::AppHandle) {
    match quick_window(app) {
        Ok(w) => {
            let _ = w.center();
            let _ = w.show();
            let _ = w.set_focus();
        }
        Err(e) => eprintln!("[SnipVault] quick-capture window error: {e}"),
    }
}

/// Toggle the quick-capture window: hide it if it's up, otherwise show + focus.
#[cfg(desktop)]
fn toggle_quick_window(app: &tauri::AppHandle) {
    match quick_window(app) {
        Ok(w) => {
            if w.is_visible().unwrap_or(false) {
                let _ = w.hide();
            } else {
                let _ = w.center();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        Err(e) => eprintln!("[SnipVault] quick-capture window error: {e}"),
    }
}

/// Bring the main window to the foreground (from the tray).
#[cfg(desktop)]
fn show_main_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Decide which database (if any) to open on startup.
    let cfg = load_config();
    let mut app_state = AppState { db: None, open_error: None };

    let startup_path = match &cfg.db_path {
        Some(p) => Some(PathBuf::from(p)),
        // Back-compat: if there's no config yet but a database already exists at
        // the default location (installs from before this feature), adopt it so
        // existing users aren't prompted to set up again.
        None => {
            let d = default_db_path();
            if d.exists() { Some(d) } else { None }
        }
    };

    if let Some(path) = startup_path {
        if path.exists() {
            let opened = open_database(&path);
            if let Err(e) = &opened {
                app_state.open_error = Some(e.clone());
            }
            if let Ok(db) = opened {
                // Name this device so local writes are stamped (for the sync
                // "last edited on…" hint). Empty name → rows keep "" (unknown).
                db.set_device(&cfg.device_name);
                // Opt-in launch backup: write one snapshot if enabled and none
                // was taken within the configured interval (0 = every launch,
                // 1 = daily, 7 = weekly…). Best-effort — a backup failure must
                // never block the app from starting.
                if cfg.auto_backup
                    && !backed_up_within_days(&backups_dir(), cfg.backup_interval_days)
                {
                    let keep = if cfg.backup_keep == 0 {
                        default_backup_keep()
                    } else {
                        cfg.backup_keep
                    };
                    let _ = write_snapshot(&db, keep);
                }
                // Opt-in Trash auto-purge: blank the content of tombstones older
                // than the retention window (keeping them for sync). Best-effort.
                if cfg.trash_retention_days > 0 {
                    let _ = db.purge_deleted_older_than(cfg.trash_retention_days as i64);
                }
                app_state.db = Some(db);
                // Persist the path if it was only inferred (no config yet),
                // keeping any other fields already in the config.
                if cfg.db_path.is_none() {
                    let mut merged = load_config();
                    merged.db_path = Some(path.to_string_lossy().into_owned());
                    let _ = save_config(&merged);
                }
            }
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_opener::init())
        // Closing the quick-capture window just hides it (the tray/hotkey bring
        // it back); it never quits the app or is destroyed.
        .on_window_event(|window, event| {
            if window.label() == "quick" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| {
            #[cfg(desktop)]
            {
                use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
                use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
                use tauri_plugin_global_shortcut::ShortcutState;

                // Global hotkey: one handler that toggles the quick-capture window
                // whenever the (single) registered shortcut is pressed.
                app.handle().plugin(
                    tauri_plugin_global_shortcut::Builder::new()
                        .with_handler(|app, _shortcut, event| {
                            if event.state() == ShortcutState::Pressed {
                                toggle_quick_window(app);
                            }
                        })
                        .build(),
                )?;

                let cfg = load_config();
                if cfg.quick_capture_enabled {
                    let shortcut = resolved_quick_shortcut(&cfg);
                    if let Err(e) = apply_global_shortcut(app.handle(), true, &shortcut) {
                        // A bad saved accelerator shouldn't stop the app from
                        // launching — log it and carry on (the tray still works).
                        eprintln!("[SnipVault] {e}");
                    }
                }

                // System tray: left-click opens the main window; the menu offers
                // quick capture, open, and quit.
                let quick_item =
                    MenuItemBuilder::with_id("quick", "Quick capture").build(app)?;
                let show_item =
                    MenuItemBuilder::with_id("show", "Open SnipVault").build(app)?;
                let sep = PredefinedMenuItem::separator(app)?;
                let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
                let menu = MenuBuilder::new(app)
                    .items(&[&quick_item, &show_item, &sep, &quit_item])
                    .build()?;

                let mut tray = TrayIconBuilder::with_id("main-tray")
                    .tooltip("SnipVault")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| match event.id().as_ref() {
                        "quick" => show_quick_window(app),
                        "show" => show_main_window(app),
                        "quit" => app.exit(0),
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            show_main_window(tray.app_handle());
                        }
                    });
                if let Some(icon) = app.default_window_icon() {
                    tray = tray.icon(icon.clone());
                }
                tray.build(app)?;
            }
            Ok(())
        })
        .manage(Mutex::new(app_state))
        .invoke_handler(tauri::generate_handler![
            get_snippets,
            get_deleted,
            purge_deleted,
            create_snippet,
            update_snippet,
            rewrite_tag,
            get_revisions,
            delete_snippet,
            set_favorite,
            record_copy,
            restore_snippet,
            get_init_status,
            initialize_new_db,
            create_db_with_dialog,
            use_existing_db_with_dialog,
            get_database_path,
            backup_database_with_dialog,
            get_backups_dir,
            backup_to_folder,
            get_backup_settings,
            set_backup_settings,
            get_trash_retention_days,
            set_trash_retention_days,
            get_device_name,
            set_device_name,
            get_ai_settings,
            set_ai_settings,
            ai_request,
            restore_from_backup_with_dialog,
            open_backups_dir,
            get_db_encryption,
            set_db_encryption,
            open_local_network_settings,
            get_sync_server,
            set_sync_server,
            sync_now,
            clear_remote_config,
            get_all_for_sync,
            apply_sync_records,
            get_quick_capture_settings,
            set_quick_capture_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod local_network_hint_tests {
    use super::local_network_hint;

    const BLOCKED: &str = "TCP 192.168.1.20:443: No route to host (os error 65) · HTTP: error sending request";

    #[test]
    fn hints_on_macos_local_network_denial() {
        let hint = local_network_hint(BLOCKED, true).expect("hint expected");
        assert!(hint.contains("Local Network"));
    }

    #[test]
    fn no_hint_elsewhere_or_for_other_errors() {
        assert_eq!(local_network_hint(BLOCKED, false), None);
        assert_eq!(local_network_hint("TCP 10.0.0.2:3000: Connection refused (os error 61)", true), None);
        assert_eq!(local_network_hint("DNS vault.lan: failed to lookup address", true), None);
    }
}

#[cfg(test)]
mod convert_database_tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn temp_db_path() -> PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("snipvault_convert_{}_{n}.db", std::process::id()))
    }

    fn add(db: &Database, title: &str) {
        let input: db::CreateSnippetInput = serde_json::from_value(serde_json::json!({
            "title": title, "code": "body", "language": "text"
        }))
        .unwrap();
        db.create_snippet(input).unwrap();
    }

    fn leftovers(path: &Path) -> Vec<PathBuf> {
        ["encrypt", "previous"]
            .iter()
            .map(|t| db::sibling_temp_path(path, t))
            .filter(|p| p.exists())
            .collect()
    }

    #[test]
    fn encrypts_and_decrypts_in_place_keeping_every_row() {
        let path = temp_db_path();
        let db = Database::open(&path).unwrap();
        add(&db, "one");
        add(&db, "two");
        let before = db.count_all().unwrap();

        let (db, result) = convert_database(db, Some(KEY));
        result.unwrap();
        let db = db.unwrap();
        assert!(db.is_encrypted());
        assert!(db::is_encrypted_file(&path));
        assert_eq!(db.count_all().unwrap(), before);
        assert!(leftovers(&path).is_empty(), "temp files left: {:?}", leftovers(&path));
        // Still usable after the swap.
        add(&db, "three");

        let (db, result) = convert_database(db, None);
        result.unwrap();
        let db = db.unwrap();
        assert!(!db.is_encrypted());
        assert!(!db::is_encrypted_file(&path));
        assert_eq!(db.count_all().unwrap(), before + 1);
        assert!(leftovers(&path).is_empty());

        drop(db);
        db::remove_db_files(&path);
    }
}

