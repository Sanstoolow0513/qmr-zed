use std::path::{Path, PathBuf};

use anyhow::Context as _;
use chrono::{DateTime, Utc};
use collections::{HashMap, HashSet};
use db::{
    sqlez::{
        bindable::Column, domain::Domain, statement::Statement,
        thread_safe_connection::ThreadSafeConnection,
    },
    sqlez_macros::sql,
};
use futures::{FutureExt, future::Shared};
use gpui::{AppContext as _, Entity, Global, Task};
use remote::{RemoteConnectionOptions, same_remote_connection_identity};
use ui::{App, Context, SharedString};
use util::ResultExt as _;
use workspace::PathList;

use crate::workspace_terminal_panel::TerminalId;
use project::WorktreePaths;

pub fn init(cx: &mut App) {
    TerminalMetadataStore::init_global(cx);
}

struct GlobalTerminalMetadataStore(Entity<TerminalMetadataStore>);
impl Global for GlobalTerminalMetadataStore {}

#[cfg(any(test, feature = "test-support"))]
pub struct TestTerminalMetadataDbName(pub String);
#[cfg(any(test, feature = "test-support"))]
impl Global for TestTerminalMetadataDbName {}

#[cfg(any(test, feature = "test-support"))]
impl TestTerminalMetadataDbName {
    pub fn global(cx: &App) -> String {
        cx.try_global::<Self>()
            .map(|global| global.0.clone())
            .unwrap_or_else(|| {
                let thread = std::thread::current();
                let test_name = thread.name().unwrap_or("unknown_test");
                format!("TERMINAL_THREAD_METADATA_DB_{}", test_name)
            })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TerminalMetadata {
    pub terminal_id: TerminalId,
    pub title: SharedString,
    pub custom_title: Option<SharedString>,
    pub created_at: DateTime<Utc>,
    pub worktree_paths: WorktreePaths,
    pub remote_connection: Option<RemoteConnectionOptions>,
    pub working_directory: Option<PathBuf>,
    pub force_local: bool,
    pub workspace_id: Option<workspace::WorkspaceId>,
}

impl TerminalMetadata {
    pub fn folder_paths(&self) -> &PathList {
        self.worktree_paths.folder_path_list()
    }

    pub fn main_worktree_paths(&self) -> &PathList {
        self.worktree_paths.main_worktree_path_list()
    }

    pub fn display_title(&self) -> SharedString {
        compose_terminal_thread_title(
            self.title.as_ref(),
            self.custom_title.as_ref().map(|title| title.as_ref()),
        )
    }

    pub fn editable_title(&self) -> SharedString {
        self.custom_title.clone().unwrap_or_else(|| {
            SharedString::from(terminal_title_without_prefix(self.title.as_ref()).to_string())
        })
    }
}

pub(crate) fn compose_terminal_thread_title(
    terminal_title: &str,
    custom_title: Option<&str>,
) -> SharedString {
    let Some(custom_title) = custom_title.filter(|title| !title.trim().is_empty()) else {
        return match windows_shell_name(terminal_title) {
            Some(name) => name.into(),
            None => terminal_title.to_owned().into(),
        };
    };

    if let Some(prefix) = terminal_title_prefix(terminal_title) {
        SharedString::from(format!("{prefix}{custom_title}"))
    } else {
        SharedString::from(custom_title.to_string())
    }
}

pub(crate) fn terminal_title_without_prefix(title: &str) -> &str {
    terminal_title_prefix(title)
        .map(|prefix| &title[prefix.len()..])
        .or_else(|| windows_shell_name(title))
        .unwrap_or(title)
}

fn windows_shell_name(title: &str) -> Option<&'static str> {
    let path = title
        .strip_prefix('"')
        .and_then(|title| title.strip_suffix('"'))
        .unwrap_or(title);
    let (directory, name) = path.rsplit_once(['\\', '/']).unwrap_or(("", path));
    let name = if name.eq_ignore_ascii_case("pwsh.exe") {
        "pwsh"
    } else if name.eq_ignore_ascii_case("cmd.exe") {
        "cmd"
    } else {
        return None;
    };

    if path.contains(['\\', '/']) {
        let directory = directory.strip_prefix(r"\\?\").unwrap_or(directory);
        let directory = match directory.as_bytes() {
            [drive, b':', ..] if drive.is_ascii_alphabetic() => &directory[2..],
            _ => directory,
        };
        let windows = util::paths::PathStyle::Windows;
        let path = Path::new(path);
        // Only shorten standalone executables. An OSC title can also be a command or prose.
        if !windows.is_absolute(path)
            || windows.file_name(path).is_none()
            || directory.starts_with(r"\\.\")
            || directory.contains(['"', '<', '>', '|', ':', '*', '?'])
            || directory.chars().any(char::is_control)
            || directory.to_ascii_lowercase().contains(".exe ")
            || directory
                .split_whitespace()
                .skip(1)
                .any(|word| word.starts_with(['-', '/']))
        {
            return None;
        }
    }
    Some(name)
}

pub(crate) fn normalize_terminal_custom_title(
    terminal_title: &str,
    edited_title: SharedString,
) -> Option<SharedString> {
    if edited_title.trim().is_empty()
        || edited_title == terminal_title
        || edited_title == terminal_title_without_prefix(terminal_title)
    {
        None
    } else {
        Some(edited_title)
    }
}

pub fn terminal_title_prefix(title: &str) -> Option<&str> {
    let mut prefix_byte_len = 0;
    let mut saw_prefix_character = false;
    let mut saw_whitespace_after_prefix = false;

    let mut chars = title.chars().peekable();
    while let Some(character) = chars.next() {
        if character.is_alphanumeric() {
            return None;
        }

        if character.is_whitespace() {
            if !saw_prefix_character {
                return None;
            }

            prefix_byte_len += character.len_utf8();
            saw_whitespace_after_prefix = true;

            while let Some(character) = chars.peek() {
                if !character.is_whitespace() {
                    break;
                }

                prefix_byte_len += character.len_utf8();
                chars.next();
            }

            break;
        }

        saw_prefix_character = true;
        prefix_byte_len += character.len_utf8();
    }

    if saw_whitespace_after_prefix {
        Some(&title[..prefix_byte_len])
    } else {
        None
    }
}

pub struct TerminalMetadataStore {
    db: TerminalThreadMetadataDb,
    terminals: HashMap<TerminalId, TerminalMetadata>,
    terminals_by_paths: HashMap<PathList, HashSet<TerminalId>>,
    terminals_by_main_paths: HashMap<PathList, HashSet<TerminalId>>,
    reload_task: Option<Shared<Task<()>>>,
    pending_terminal_ops_tx: async_channel::Sender<DbOperation>,
    _db_operations_task: Task<()>,
}

#[derive(Debug, PartialEq)]
enum DbOperation {
    Upsert(TerminalMetadata),
    Delete(TerminalId),
}

impl DbOperation {
    fn id(&self) -> TerminalId {
        match self {
            DbOperation::Upsert(metadata) => metadata.terminal_id,
            DbOperation::Delete(terminal_id) => *terminal_id,
        }
    }
}

impl TerminalMetadataStore {
    #[cfg(not(any(test, feature = "test-support")))]
    pub fn init_global(cx: &mut App) {
        if cx.has_global::<GlobalTerminalMetadataStore>() {
            return;
        }

        let db = TerminalThreadMetadataDb::global(cx);
        let terminal_store = cx.new(|cx| Self::new(db, cx));
        cx.set_global(GlobalTerminalMetadataStore(terminal_store));
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn init_global(cx: &mut App) {
        let db_name = TestTerminalMetadataDbName::global(cx);
        let db = gpui::block_on(db::open_test_db::<db::AppMigrator>(&db_name));
        let terminal_store = cx.new(|cx| Self::new(TerminalThreadMetadataDb(db), cx));
        cx.set_global(GlobalTerminalMetadataStore(terminal_store));
    }

    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalTerminalMetadataStore>()
            .map(|store| store.0.clone())
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalTerminalMetadataStore>().0.clone()
    }

    pub(crate) fn import_legacy_terminals(
        &mut self,
        workspace_id: workspace::WorkspaceId,
        worktree_paths: WorktreePaths,
        remote_connection: Option<RemoteConnectionOptions>,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        let db = self.db.clone();
        cx.spawn(async move |this, cx| {
            let rows = db
                .write(move |conn| {
                    conn.with_savepoint("import_legacy_terminals", || {
                        let pending = conn.select_bound::<i64, (Option<String>, Option<String>)>(
                            "SELECT NULLIF(working_directory, ''), custom_title FROM pending_sidebar_terminals
                         WHERE workspace_id = ? ORDER BY item_id",
                        )?(workspace_id.into())?;
                        let mut imported = Vec::with_capacity(pending.len());
                        for (cwd, title) in pending {
                            // Legacy remote PTYs never recorded a cwd. A saved cwd in a
                            // remote workspace therefore belongs to a shell on the client.
                            let force_local = remote_connection.is_some() && cwd.is_some();
                            let row = TerminalMetadata {
                                terminal_id: TerminalId::new(),
                                title: "Terminal".into(),
                                custom_title: title.map(Into::into),
                                created_at: Utc::now(),
                                worktree_paths: worktree_paths.clone(),
                                remote_connection: remote_connection.clone(),
                                working_directory: cwd.map(Into::into),
                                force_local,
                                workspace_id: Some(workspace_id),
                            };
                            TerminalThreadMetadataDb::save_on(conn, &row)?;
                            imported.push(row);
                        }
                        conn.exec_bound::<i64>(
                            "DELETE FROM pending_sidebar_terminals WHERE workspace_id = ?",
                        )?(workspace_id.into())?;
                        Ok(imported)
                    })
                })
                .await?;
            if !rows.is_empty() {
                this.update(cx, |this, cx| {
                    for row in rows {
                        this.cache_terminal_metadata(row);
                    }
                    cx.notify();
                })?;
            }
            Ok(())
        })
    }

    pub fn entry(&self, terminal_id: TerminalId) -> Option<&TerminalMetadata> {
        self.terminals.get(&terminal_id)
    }

    pub fn entries(&self) -> impl Iterator<Item = &TerminalMetadata> + '_ {
        self.terminals.values()
    }

    pub fn reload_task(&self) -> Shared<Task<()>> {
        self.reload_task
            .clone()
            .unwrap_or_else(|| Task::ready(()).shared())
    }

    pub fn entries_for_path<'a>(
        &'a self,
        path_list: &PathList,
        remote_connection: Option<&'a RemoteConnectionOptions>,
    ) -> impl Iterator<Item = &'a TerminalMetadata> + 'a {
        self.terminals_by_paths
            .get(path_list)
            .into_iter()
            .flatten()
            .filter_map(|id| self.terminals.get(id))
            .filter(move |terminal| {
                same_remote_connection_identity(
                    terminal.remote_connection.as_ref(),
                    remote_connection,
                )
            })
    }

    pub fn entries_for_main_worktree_path<'a>(
        &'a self,
        path_list: &PathList,
        remote_connection: Option<&'a RemoteConnectionOptions>,
    ) -> impl Iterator<Item = &'a TerminalMetadata> + 'a {
        self.terminals_by_main_paths
            .get(path_list)
            .into_iter()
            .flatten()
            .filter_map(|id| self.terminals.get(id))
            .filter(move |terminal| {
                same_remote_connection_identity(
                    terminal.remote_connection.as_ref(),
                    remote_connection,
                )
            })
    }

    pub fn path_is_referenced_by_terminal(
        &self,
        terminal_id: Option<TerminalId>,
        path: &Path,
        remote_connection: Option<&RemoteConnectionOptions>,
    ) -> bool {
        self.entries().any(|terminal| {
            Some(terminal.terminal_id) != terminal_id
                && same_remote_connection_identity(
                    terminal.remote_connection.as_ref(),
                    remote_connection,
                )
                && terminal
                    .folder_paths()
                    .paths()
                    .iter()
                    .any(|folder_path| folder_path.as_path() == path)
        })
    }

    pub fn save(&mut self, metadata: TerminalMetadata, cx: &mut Context<Self>) {
        self.save_internal(metadata);
        cx.notify();
    }

    pub fn rename_terminal(
        &mut self,
        terminal_id: TerminalId,
        title: SharedString,
        cx: &mut Context<Self>,
    ) {
        let Some(mut metadata) = self.entry(terminal_id).cloned() else {
            return;
        };
        let custom_title = normalize_terminal_custom_title(metadata.title.as_ref(), title);
        if metadata.custom_title == custom_title {
            return;
        }

        metadata.custom_title = custom_title;
        self.save_internal(metadata);
        cx.notify();
    }

    pub fn change_worktree_paths(
        &mut self,
        current_folder_paths: &PathList,
        workspace_id: Option<workspace::WorkspaceId>,
        remote_connection: Option<&RemoteConnectionOptions>,
        mutate: impl Fn(&mut WorktreePaths),
        cx: &mut Context<Self>,
    ) {
        let terminal_ids: Vec<_> = self
            .terminals_by_paths
            .get(current_folder_paths)
            .into_iter()
            .flatten()
            .filter(|id| {
                self.terminals.get(id).is_some_and(|terminal| {
                    (!current_folder_paths.is_empty()
                        || workspace_id.is_some() && terminal.workspace_id == workspace_id)
                        && same_remote_connection_identity(
                            terminal.remote_connection.as_ref(),
                            remote_connection,
                        )
                })
            })
            .copied()
            .collect();

        if terminal_ids.is_empty() {
            return;
        }

        for terminal_id in terminal_ids {
            if let Some(mut terminal) = self.terminals.get(&terminal_id).cloned() {
                mutate(&mut terminal.worktree_paths);
                terminal.workspace_id = workspace_id;
                self.save_internal(terminal);
            }
        }

        cx.notify();
    }

    fn save_internal(&mut self, mut metadata: TerminalMetadata) {
        metadata.working_directory = metadata
            .working_directory
            .filter(|cwd| !cwd.as_os_str().is_empty());
        if let Some(existing) = self.terminals.get(&metadata.terminal_id) {
            if existing.folder_paths() != metadata.folder_paths()
                && let Some(ids) = self.terminals_by_paths.get_mut(existing.folder_paths())
            {
                ids.remove(&metadata.terminal_id);
            }

            if existing.main_worktree_paths() != metadata.main_worktree_paths()
                && let Some(ids) = self
                    .terminals_by_main_paths
                    .get_mut(existing.main_worktree_paths())
            {
                ids.remove(&metadata.terminal_id);
            }
        }

        self.cache_terminal_metadata(metadata.clone());
        self.pending_terminal_ops_tx
            .try_send(DbOperation::Upsert(metadata))
            .log_err();
    }

    fn cache_terminal_metadata(&mut self, metadata: TerminalMetadata) {
        self.terminals
            .insert(metadata.terminal_id, metadata.clone());

        self.terminals_by_paths
            .entry(metadata.folder_paths().clone())
            .or_default()
            .insert(metadata.terminal_id);

        if !metadata.main_worktree_paths().is_empty() {
            self.terminals_by_main_paths
                .entry(metadata.main_worktree_paths().clone())
                .or_default()
                .insert(metadata.terminal_id);
        }
    }

    pub fn delete(&mut self, terminal_id: TerminalId, cx: &mut Context<Self>) {
        if let Some(terminal) = self.terminals.remove(&terminal_id) {
            if let Some(ids) = self.terminals_by_paths.get_mut(terminal.folder_paths()) {
                ids.remove(&terminal_id);
            }
            if !terminal.main_worktree_paths().is_empty()
                && let Some(ids) = self
                    .terminals_by_main_paths
                    .get_mut(terminal.main_worktree_paths())
            {
                ids.remove(&terminal_id);
            }
        }
        self.pending_terminal_ops_tx
            .try_send(DbOperation::Delete(terminal_id))
            .log_err();
        cx.notify();
    }

    fn new(db: TerminalThreadMetadataDb, cx: &mut Context<Self>) -> Self {
        let (tx, rx) = async_channel::unbounded();
        let _db_operations_task = cx.background_spawn({
            let db = db.clone();
            async move {
                while let Ok(first_update) = rx.recv().await {
                    let mut updates = vec![first_update];
                    while let Ok(update) = rx.try_recv() {
                        updates.push(update);
                    }
                    let updates = Self::dedup_db_operations(updates);
                    for operation in updates {
                        match operation {
                            DbOperation::Upsert(metadata) => {
                                db.save(metadata).await.log_err();
                            }
                            DbOperation::Delete(terminal_id) => {
                                db.delete(terminal_id).await.log_err();
                            }
                        }
                    }
                }
            }
        });

        let mut this = Self {
            db,
            terminals: HashMap::default(),
            terminals_by_paths: HashMap::default(),
            terminals_by_main_paths: HashMap::default(),
            reload_task: None,
            pending_terminal_ops_tx: tx,
            _db_operations_task,
        };
        this.reload(cx);
        this
    }

    fn dedup_db_operations(operations: Vec<DbOperation>) -> Vec<DbOperation> {
        let mut ops = HashMap::default();
        for operation in operations.into_iter().rev() {
            if ops.contains_key(&operation.id()) {
                continue;
            }
            ops.insert(operation.id(), operation);
        }
        ops.into_values().collect()
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let db = self.db.clone();
        self.reload_task = Some(
            cx.spawn(async move |this, cx| {
                let rows = cx
                    .background_spawn(async move {
                        db.list()
                            .context("Failed to fetch terminal thread metadata")
                    })
                    .await
                    .log_err()
                    .unwrap_or_default();

                this.update(cx, |this, cx| {
                    this.terminals.clear();
                    this.terminals_by_paths.clear();
                    this.terminals_by_main_paths.clear();

                    for row in rows {
                        this.cache_terminal_metadata(row);
                    }

                    cx.notify();
                })
                .ok();
            })
            .shared(),
        );
    }
}

struct TerminalThreadMetadataDb(ThreadSafeConnection);

impl Domain for TerminalThreadMetadataDb {
    const NAME: &str = stringify!(TerminalThreadMetadataDb);

    const MIGRATIONS: &[&str] = &[
        sql!(
            CREATE TABLE IF NOT EXISTS sidebar_terminal_threads(
                terminal_id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                custom_title TEXT,
                created_at TEXT NOT NULL,
                working_directory TEXT,
                folder_paths TEXT,
                folder_paths_order TEXT,
                main_worktree_paths TEXT,
                main_worktree_paths_order TEXT,
                remote_connection TEXT
            ) STRICT;
        ),
        r#"
        ALTER TABLE sidebar_terminal_threads ADD COLUMN force_local INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE sidebar_terminal_threads ADD COLUMN workspace_id INTEGER;
        CREATE TABLE pending_sidebar_terminals(
            workspace_id INTEGER NOT NULL, item_id INTEGER NOT NULL,
            working_directory TEXT, custom_title TEXT,
            PRIMARY KEY(workspace_id, item_id)
        ) STRICT;
        INSERT INTO pending_sidebar_terminals
            SELECT i.workspace_id, i.item_id, t.working_directory_path, t.custom_title
            FROM items i JOIN terminals t USING(workspace_id, item_id) WHERE i.kind = 'Terminal';
        INSERT OR IGNORE INTO pending_sidebar_terminals
            SELECT w.workspace_id, j.atom, t.working_directory_path, t.custom_title
            FROM workspaces w
            JOIN kv_store k ON k.key = '"TerminalPanel"-"' || w.workspace_id || '"'
            JOIN json_tree(CASE WHEN json_valid(k.value) THEN k.value ELSE '{}' END, '$.items') j
            LEFT JOIN terminals t ON t.workspace_id = w.workspace_id AND t.item_id = j.atom
            WHERE j.type = 'integer' AND typeof(j.key) = 'integer'
                AND (j.path = '$.items' OR j.path LIKE '%.Pane.children');
    "#,
        // The panel import also captured tabs without metadata. Their pending rows may
        // already have been consumed, so exclude those tabs even if the queue is empty.
        r#"
        INSERT OR IGNORE INTO pending_sidebar_terminals(workspace_id, item_id)
            SELECT i.workspace_id, i.item_id
            FROM items i LEFT JOIN terminals t USING(workspace_id, item_id)
            WHERE i.kind = 'Terminal' AND t.item_id IS NULL
            EXCEPT
            SELECT w.workspace_id, j.atom
            FROM workspaces w
            JOIN kv_store k ON k.key = '"TerminalPanel"-"' || w.workspace_id || '"'
            JOIN json_tree(CASE WHEN json_valid(k.value) THEN k.value ELSE '{}' END, '$.items') j
            WHERE j.type = 'integer' AND typeof(j.key) = 'integer'
                AND (j.path = '$.items' OR j.path LIKE '%.Pane.children');
    "#,
        r#"
        CREATE TABLE pending_sidebar_terminals_with_owner(
            workspace_id INTEGER NOT NULL REFERENCES workspaces(workspace_id) ON DELETE CASCADE,
            item_id INTEGER NOT NULL, working_directory TEXT, custom_title TEXT,
            PRIMARY KEY(workspace_id, item_id)
        ) STRICT;
        INSERT INTO pending_sidebar_terminals_with_owner
            SELECT p.workspace_id, p.item_id, NULLIF(p.working_directory, ''), p.custom_title
            FROM pending_sidebar_terminals p JOIN workspaces w USING(workspace_id);
        DROP TABLE pending_sidebar_terminals;
        ALTER TABLE pending_sidebar_terminals_with_owner RENAME TO pending_sidebar_terminals;
        UPDATE sidebar_terminal_threads SET working_directory = NULL WHERE working_directory = '';
    "#,
        // WorkspaceDb has reserved the IDs of surviving rows. Older saves can still
        // reference deleted owners that were above that sequence.
        r#"
        WITH window_states(state) AS (
            SELECT CASE WHEN json_valid(value) THEN value ELSE '{}' END FROM scoped_kv_store
            WHERE namespace = 'multi_workspace_state'
        ), saved_workspace_ids(id) AS (
            SELECT workspace_id FROM sidebar_terminal_threads
            UNION ALL
            SELECT CAST(key AS INTEGER) FROM scoped_kv_store
            WHERE namespace IN ('workspace_terminal', 'agent_panel')
                AND CAST(CAST(key AS INTEGER) AS TEXT) = key
            UNION ALL
            SELECT json_extract(state, '$.active_workspace_id') FROM window_states
            UNION ALL
            SELECT entry.atom FROM window_states
            JOIN json_each(state, '$.ungrouped_workspace_ids') AS entry
            WHERE typeof(entry.key) = 'integer'
        )
        UPDATE sqlite_sequence SET seq = MAX(seq, COALESCE((
            SELECT MAX(id) FROM saved_workspace_ids WHERE typeof(id) = 'integer'
        ), 0))
        WHERE name = 'workspaces';
    "#,
    ];
}

db::static_connection!(
    TerminalThreadMetadataDb,
    [crate::persistence::TerminalDb, db::kvp::KeyValueStore]
);

impl TerminalThreadMetadataDb {
    pub fn list(&self) -> anyhow::Result<Vec<TerminalMetadata>> {
        self.select::<TerminalMetadata>(
            "SELECT terminal_id, title, custom_title, created_at, \
            working_directory, folder_paths, folder_paths_order, main_worktree_paths, \
            main_worktree_paths_order, remote_connection, force_local, workspace_id \
            FROM sidebar_terminal_threads \
            ORDER BY created_at DESC",
        )?()
    }

    pub async fn save(&self, row: TerminalMetadata) -> anyhow::Result<()> {
        self.write(move |conn| Self::save_on(conn, &row)).await
    }

    fn save_on(
        conn: &db::sqlez::connection::Connection,
        row: &TerminalMetadata,
    ) -> anyhow::Result<()> {
        let terminal_id = row.terminal_id.to_key_string();
        let title = row.title.to_string();
        let custom_title = row.custom_title.as_ref().map(ToString::to_string);
        let created_at = row.created_at.to_rfc3339();
        let working_directory = row
            .working_directory
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned());
        let serialized = row.folder_paths().serialize();
        let (folder_paths, folder_paths_order) = if row.folder_paths().is_empty() {
            (None, None)
        } else {
            (Some(serialized.paths), Some(serialized.order))
        };
        let main_serialized = row.main_worktree_paths().serialize();
        let (main_worktree_paths, main_worktree_paths_order) =
            if row.main_worktree_paths().is_empty() {
                (None, None)
            } else {
                (Some(main_serialized.paths), Some(main_serialized.order))
            };
        let remote_connection = row
            .remote_connection
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .context("serialize terminal thread remote connection")?;

        let sql = "INSERT INTO sidebar_terminal_threads(terminal_id, title, custom_title, created_at, working_directory, folder_paths, folder_paths_order, main_worktree_paths, main_worktree_paths_order, remote_connection, force_local, workspace_id) \
                       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
                       ON CONFLICT(terminal_id) DO UPDATE SET \
                           title = excluded.title, \
                           custom_title = excluded.custom_title, \
                           created_at = excluded.created_at, \
                           working_directory = excluded.working_directory, \
                           folder_paths = excluded.folder_paths, \
                           folder_paths_order = excluded.folder_paths_order, \
                           main_worktree_paths = excluded.main_worktree_paths, \
                           main_worktree_paths_order = excluded.main_worktree_paths_order, \
                           remote_connection = excluded.remote_connection, force_local = excluded.force_local, workspace_id = excluded.workspace_id";
        let mut stmt = Statement::prepare(conn, sql)?;
        let mut i = stmt.bind(&terminal_id, 1)?;
        i = stmt.bind(&title, i)?;
        i = stmt.bind(&custom_title, i)?;
        i = stmt.bind(&created_at, i)?;
        i = stmt.bind(&working_directory, i)?;
        i = stmt.bind(&folder_paths, i)?;
        i = stmt.bind(&folder_paths_order, i)?;
        i = stmt.bind(&main_worktree_paths, i)?;
        i = stmt.bind(&main_worktree_paths_order, i)?;
        i = stmt.bind(&remote_connection, i)?;
        i = stmt.bind(&row.force_local, i)?;
        stmt.bind(&row.workspace_id.map(i64::from), i)?;
        stmt.exec()
    }

    pub async fn delete(&self, terminal_id: TerminalId) -> anyhow::Result<()> {
        let terminal_id = terminal_id.to_key_string();
        self.write(move |conn| {
            let mut stmt = Statement::prepare(
                conn,
                "DELETE FROM sidebar_terminal_threads WHERE terminal_id = ?",
            )?;
            stmt.bind(&terminal_id, 1)?;
            stmt.exec()
        })
        .await
    }
}

impl Column for TerminalMetadata {
    fn column(statement: &mut Statement, start_index: i32) -> anyhow::Result<(Self, i32)> {
        let (terminal_id, next): (String, i32) = Column::column(statement, start_index)?;
        let (title, next): (String, i32) = Column::column(statement, next)?;
        let (custom_title, next): (Option<String>, i32) = Column::column(statement, next)?;
        let (created_at, next): (String, i32) = Column::column(statement, next)?;
        let (working_directory, next): (Option<String>, i32) = Column::column(statement, next)?;
        let (folder_paths_str, next): (Option<String>, i32) = Column::column(statement, next)?;
        let (folder_paths_order_str, next): (Option<String>, i32) =
            Column::column(statement, next)?;
        let (main_worktree_paths_str, next): (Option<String>, i32) =
            Column::column(statement, next)?;
        let (main_worktree_paths_order_str, next): (Option<String>, i32) =
            Column::column(statement, next)?;
        let (remote_connection_json, next): (Option<String>, i32) =
            Column::column(statement, next)?;

        let (force_local, next) = Column::column(statement, next)?;
        let (workspace_id, next): (Option<i64>, _) = Column::column(statement, next)?;
        let folder_paths = folder_paths_str
            .map(|paths| {
                PathList::deserialize(&util::path_list::SerializedPathList {
                    paths,
                    order: folder_paths_order_str.unwrap_or_default(),
                })
            })
            .unwrap_or_default();

        let main_worktree_paths = main_worktree_paths_str
            .map(|paths| {
                PathList::deserialize(&util::path_list::SerializedPathList {
                    paths,
                    order: main_worktree_paths_order_str.unwrap_or_default(),
                })
            })
            .unwrap_or_default();

        let remote_connection = remote_connection_json
            .as_deref()
            .map(serde_json::from_str::<RemoteConnectionOptions>)
            .transpose()
            .context("deserialize terminal thread remote connection")?;

        let worktree_paths = WorktreePaths::from_path_lists(main_worktree_paths, folder_paths)
            .unwrap_or_else(|_| WorktreePaths::default());

        Ok((
            TerminalMetadata {
                force_local,
                workspace_id: workspace_id.map(workspace::WorkspaceId::from_i64),
                terminal_id: TerminalId::from_key_string(&terminal_id)?,
                title: SharedString::from(title),
                custom_title: custom_title
                    .filter(|title| !title.trim().is_empty())
                    .map(SharedString::from),
                created_at: DateTime::parse_from_rfc3339(&created_at)?.with_timezone(&Utc),
                worktree_paths,
                remote_connection,
                working_directory: working_directory
                    .filter(|cwd| !cwd.is_empty())
                    .map(PathBuf::from),
            },
            next,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::path::Path;

    fn init_test(cx: &mut TestAppContext) {
        cx.update(|cx| {
            TerminalMetadataStore::init_global(cx);
        });
        cx.run_until_parked();
    }

    fn metadata(title: &str, worktree_paths: WorktreePaths) -> TerminalMetadata {
        let now = Utc::now();
        TerminalMetadata {
            terminal_id: TerminalId::new(),
            force_local: false,
            workspace_id: None,
            title: SharedString::from(title.to_string()),
            custom_title: None,
            created_at: now,
            worktree_paths,
            remote_connection: None,
            working_directory: None,
        }
    }

    #[gpui::test]
    async fn test_import_legacy_terminal_layouts_once(cx: &mut TestAppContext) {
        use db::sqlez::domain::Migrator as _;
        struct PreviousSidebar;
        impl Domain for PreviousSidebar {
            const NAME: &str = TerminalThreadMetadataDb::NAME;
            const MIGRATIONS: &[&str] = &[TerminalThreadMetadataDb::MIGRATIONS[0]];
        }
        type Legacy = (
            workspace::WorkspaceDb,
            crate::persistence::TerminalDb,
            db::kvp::KeyValueStore,
            PreviousSidebar,
        );
        let db = db::open_test_db::<Legacy>(&uuid::Uuid::new_v4().to_string()).await;
        db.write(|conn| {
            conn.exec("INSERT INTO workspaces(workspace_id) VALUES(1),(2),(3)")?()?;
            conn.exec("INSERT INTO panes(pane_id, workspace_id, active) VALUES(1,1,1)")?()?;
            conn.exec("INSERT INTO items(item_id,workspace_id,pane_id,kind,position,active) VALUES
                (10,1,1,'Terminal',0,1),(11,1,1,'Editor',1,0),
                (13,1,1,'Terminal',2,0),(14,1,1,'Terminal',3,0),(15,1,1,'Terminal',4,0)")?()?;
            conn.exec("INSERT INTO terminals(workspace_id,item_id,working_directory_path,custom_title) VALUES(1,10,'/project/sub dir','named shell'),(1,11,'/stale',NULL),(1,12,'/other',NULL),(2,10,'/client/local','local shell'),(2,21,NULL,'remote shell'),(1,15,'','no directory')")?()?;
            let mut layout = conn.exec_bound::<(&str,&str)>("INSERT INTO kv_store(key,value) VALUES(?,?)")?;
            layout((r#""TerminalPanel"-"1""#, r#"{"items":{"Group":{"children":[{"Pane":{"children":[10,12,14],"active_item":12,"pinned_count":1}}],"flexes":[9]}}}"#))?;
            layout((r#""TerminalPanel"-"2""#, r#"{"items":[10,21],"active_item_id":10}"#))?;
            layout((r#""TerminalPanel"-"3""#, "{"))?;
            conn.migrate(
                TerminalThreadMetadataDb::NAME,
                &TerminalThreadMetadataDb::MIGRATIONS[..2],
                &mut TerminalThreadMetadataDb::should_allow_migration_change,
            )?;
            // Tab 14 was already imported from the panel before this upgrade.
            let imported = conn.select::<i64>(
                "DELETE FROM pending_sidebar_terminals
                 WHERE workspace_id = 1 AND item_id = 14 RETURNING item_id",
            )?()?;
            assert_eq!(imported, vec![14]);
            TerminalThreadMetadataDb::migrate(conn)?;
            let pending = conn.select::<(i64, i64)>(
                "SELECT workspace_id, item_id FROM pending_sidebar_terminals ORDER BY 1, 2",
            )?()?;
            assert_eq!(pending, vec![(1, 10), (1, 12), (1, 13), (1, 15), (2, 10), (2, 21)]);
            anyhow::Ok(())
        }).await.unwrap();

        let db = TerminalThreadMetadataDb(db);
        let store = cx.new(|cx| TerminalMetadataStore::new(db.clone(), cx));
        store.read_with(cx, |store, _| store.reload_task()).await;
        let paths = WorktreePaths::from_folder_paths(&PathList::new(&["/project"]));
        let import = |cx: &mut TestAppContext| {
            store.update(cx, |store, cx| {
                store.import_legacy_terminals(
                    workspace::WorkspaceId::from_i64(1),
                    paths.clone(),
                    None,
                    cx,
                )
            })
        };
        import(cx).await.unwrap();
        let rows = db.list().unwrap();
        assert_eq!(rows.len(), 4);
        assert!(
            rows.iter()
                .any(|row| row.custom_title.as_deref() == Some("no directory")
                    && row.working_directory.is_none())
        );
        assert!(
            rows.iter()
                .any(|row| row.custom_title.is_none() && row.working_directory.is_none())
        );
        let named = rows
            .iter()
            .find(|row| row.custom_title.as_deref() == Some("named shell"))
            .unwrap();
        assert_eq!(
            named.working_directory.as_deref(),
            Some(Path::new("/project/sub dir"))
        );
        assert_eq!(named.worktree_paths, paths);
        assert!(!named.force_local);
        let id = named.terminal_id;
        store.update(cx, |store, cx| store.delete(id, cx));
        cx.run_until_parked();
        import(cx).await.unwrap();
        assert_eq!(db.list().unwrap().len(), 3);
        assert!(store.read_with(cx, |store, _| store.entry(id).is_none()));
        assert_eq!(
            db.select::<i64>("SELECT DISTINCT workspace_id FROM pending_sidebar_terminals")
                .unwrap()()
            .unwrap(),
            vec![2]
        );

        let host = RemoteConnectionOptions::Ssh(remote::SshConnectionOptions {
            host: "development-host".into(),
            ..Default::default()
        });
        store
            .update(cx, |store, cx| {
                store.import_legacy_terminals(
                    workspace::WorkspaceId::from_i64(2),
                    paths.clone(),
                    Some(host.clone()),
                    cx,
                )
            })
            .await
            .unwrap();
        let rows = db.list().unwrap();
        let remote_workspace: Vec<_> = rows
            .iter()
            .filter(|row| row.remote_connection.as_ref() == Some(&host))
            .collect();
        assert_eq!(remote_workspace.len(), 2);
        let local_shell = remote_workspace.iter().find(|row| row.force_local).unwrap();
        assert_eq!(
            local_shell.working_directory.as_deref(),
            Some(Path::new("/client/local"))
        );
        assert_eq!(local_shell.custom_title.as_deref(), Some("local shell"));
        let remote_shell = remote_workspace
            .iter()
            .find(|row| !row.force_local)
            .unwrap();
        assert!(remote_shell.working_directory.is_none());
        assert_eq!(remote_shell.custom_title.as_deref(), Some("remote shell"));
    }

    #[gpui::test]
    async fn pending_imports_expire_with_their_workspace() {
        use db::sqlez::domain::Migrator as _;
        type LegacyTables = (
            workspace::WorkspaceDb,
            crate::persistence::TerminalDb,
            db::kvp::KeyValueStore,
        );
        let db = db::open_test_db::<LegacyTables>(&uuid::Uuid::new_v4().to_string()).await;
        db.write(|conn| {
            conn.migrate(
                TerminalThreadMetadataDb::NAME,
                &TerminalThreadMetadataDb::MIGRATIONS[..3],
                &mut TerminalThreadMetadataDb::should_allow_migration_change,
            )?;
            conn.exec("INSERT INTO workspaces(workspace_id) VALUES(1),(2)")?()?;
            conn.exec("INSERT INTO pending_sidebar_terminals VALUES
                (1,10,'/keep','keep'),(2,10,'/old','old'),(3,10,'/orphan','orphan')")?()?;
            conn.exec("INSERT INTO sidebar_terminal_threads(terminal_id,title,created_at,working_directory)
                VALUES('already-imported','saved','2026-01-01T00:00:00Z','')")?()?;

            TerminalThreadMetadataDb::migrate(conn)?;
            conn.exec("DELETE FROM workspaces WHERE workspace_id = 2")?()?;
            let allocated = conn.select::<i64>("INSERT INTO workspaces DEFAULT VALUES RETURNING workspace_id")?()?;
            assert_eq!(allocated, vec![3]);
            let pending = conn.select::<(i64, String)>(
                "SELECT workspace_id, custom_title FROM pending_sidebar_terminals",
            )?()?;
            assert_eq!(pending, vec![(1, "keep".to_owned())]);
            let directories = conn.select::<Option<String>>("SELECT working_directory FROM sidebar_terminal_threads")?()?;
            assert_eq!(directories, vec![None]);
            anyhow::Ok(())
        }).await.unwrap();
    }

    #[gpui::test]
    async fn retired_workspace_ids_are_not_reused_after_upgrade(cx: &mut TestAppContext) {
        use db::kvp::KeyValueStore;
        use workspace::WorkspaceDb;

        struct LegacyWorkspaces;
        impl Domain for LegacyWorkspaces {
            const NAME: &str = WorkspaceDb::NAME;
            const MIGRATIONS: &[&str] = WorkspaceDb::MIGRATIONS
                .split_at(WorkspaceDb::MIGRATIONS.len() - 1)
                .0;
        }

        struct LegacySidebar;
        impl Domain for LegacySidebar {
            const NAME: &str = TerminalThreadMetadataDb::NAME;
            const MIGRATIONS: &[&str] = TerminalThreadMetadataDb::MIGRATIONS
                .split_at(TerminalThreadMetadataDb::MIGRATIONS.len() - 1)
                .0;
        }

        type LegacyDb = (
            LegacyWorkspaces,
            crate::persistence::TerminalDb,
            KeyValueStore,
            LegacySidebar,
        );
        type UpgradedDb = (
            WorkspaceDb,
            crate::persistence::TerminalDb,
            KeyValueStore,
            TerminalThreadMetadataDb,
        );

        for legacy_reference in [
            "INSERT INTO sidebar_terminal_threads(terminal_id, title, created_at, workspace_id)
                VALUES('old-shell', 'old shell', '2026-01-01T00:00:00Z', 7)",
            r#"INSERT INTO scoped_kv_store VALUES('workspace_terminal', '7', '{}')"#,
            r#"INSERT INTO scoped_kv_store VALUES('agent_panel', '7', '{}')"#,
            r#"INSERT INTO scoped_kv_store VALUES('multi_workspace_state', '2', '{"active_workspace_id":7}')"#,
            r#"INSERT INTO scoped_kv_store VALUES('multi_workspace_state', '2', '{"ungrouped_workspace_ids":[7]}')"#,
        ] {
            let name = uuid::Uuid::new_v4().to_string();
            let legacy = db::open_test_db::<LegacyDb>(&name).await;
            legacy
                .write(move |conn| {
                    conn.exec(
                        "INSERT INTO workspaces(workspace_id, identity_paths, native_window_state)
                    VALUES(1,'project identity',X'CAFE'),(7,NULL,NULL)",
                    )?()?;
                    conn.exec("INSERT INTO panes(pane_id, workspace_id, active) VALUES(1,1,1)")?()?;
                    conn.exec(
                        "INSERT INTO scoped_kv_store VALUES('multi_workspace_state', '1', '{')",
                    )?()?;
                    conn.exec(legacy_reference)?()?;
                    conn.exec("DELETE FROM workspaces WHERE workspace_id = 7")?()?;
                    anyhow::Ok(())
                })
                .await
                .unwrap();

            let db = db::open_test_db::<UpgradedDb>(&name).await;
            assert_eq!(
                db.select_row::<(String, Vec<u8>)>(
                    "SELECT identity_paths, native_window_state FROM workspaces JOIN panes USING(workspace_id)",
                ).unwrap()().unwrap(),
                Some(("project identity".into(), vec![0xca, 0xfe])),
            );
            let workspace_db = cx.update(|cx| {
                cx.set_global(db::AppDatabase(db));
                WorkspaceDb::global(cx)
            });
            let id = workspace_db.next_id().await.unwrap();
            assert_eq!(i64::from(id), 8, "{legacy_reference}");
            workspace_db.delete_workspace_by_id(id).await.unwrap();
            assert_eq!(i64::from(workspace_db.next_id().await.unwrap()), 9);
        }
    }

    #[test]
    fn test_terminal_title_prefix_preserves_non_alphanumeric_prefixes() {
        assert_eq!(terminal_title_prefix("✳ Thinking"), Some("✳ "));
        assert_eq!(terminal_title_prefix(">>>   Thinking"), Some(">>>   "));
        assert_eq!(terminal_title_prefix("⠋ Running"), Some("⠋ "));
        assert_eq!(terminal_title_prefix("* Claude"), Some("* "));
        assert_eq!(terminal_title_prefix("✳Thinking"), None);
        assert_eq!(terminal_title_prefix("Thinking"), None);
        assert_eq!(terminal_title_prefix(" Thinking"), None);
        assert_eq!(terminal_title_prefix("✳"), None);
        assert_eq!(terminal_title_prefix("v1 Running"), None);
    }

    #[test]
    fn standalone_shell_paths_have_short_titles() {
        let mut terminal = metadata("", WorktreePaths::default());
        for (raw, expected) in [
            (r"C:\Program Files\PowerShell\7\pwsh.exe", "pwsh"),
            (r#""C:\Program Files\PowerShell\7\pwsh.exe""#, "pwsh"),
            (r"\\?\C:\Windows\System32\CMD.EXE", "cmd"),
            (r"\\server\share\cmd.exe", "cmd"),
            ("C:/Windows/System32/cmd.exe", "cmd"),
            ("PWSH.EXE", "pwsh"),
            ("cmd.exe", "cmd"),
        ] {
            terminal.title = raw.into();
            assert_eq!(terminal.display_title().as_ref(), expected, "{raw}");
            assert_eq!(terminal.editable_title().as_ref(), expected, "{raw}");
            assert_eq!(normalize_terminal_custom_title(raw, expected.into()), None);
            assert_eq!(terminal.title.as_ref(), raw);
        }
        for raw in [
            "Fix pwsh.exe",
            "⠋ Reviewing changes",
            "repo — pwsh.exe",
            r"C:\Windows\powershell.exe",
            r"C:\tools\cmd.exe /c scripts\pwsh.exe",
            r"C:\tools\other --run scripts\cmd.exe",
            r"Switch to C:\Windows\cmd.exe",
            r"relative\cmd.exe",
            r"\cmd.exe",
            r"\\server\cmd.exe",
            r"\\.\pipe\cmd.exe",
        ] {
            terminal.title = raw.into();
            assert_eq!(terminal.display_title().as_ref(), raw);
        }
        terminal.title = r"C:\Windows\System32\cmd.exe".into();
        terminal.custom_title = Some(r"C:\tools\pwsh.exe".into());
        assert_eq!(terminal.display_title().as_ref(), r"C:\tools\pwsh.exe");
    }

    #[test]
    fn test_terminal_thread_display_title_combines_raw_and_custom_titles() {
        let mut metadata = metadata(
            "⠋ Thinking",
            WorktreePaths::from_folder_paths(&PathList::default()),
        );
        metadata.custom_title = Some("Fix bug".into());
        assert_eq!(metadata.display_title().as_ref(), "⠋ Fix bug");

        metadata.title = "Thinking".into();
        assert_eq!(metadata.display_title().as_ref(), "Fix bug");
    }

    #[gpui::test]
    async fn test_rename_terminal_updates_stored_custom_title(cx: &mut TestAppContext) {
        init_test(cx);

        let metadata = metadata(
            "⠋ Dev Server",
            WorktreePaths::from_folder_paths(&PathList::default()),
        );
        let terminal_id = metadata.terminal_id;

        cx.update(|cx| {
            TerminalMetadataStore::global(cx).update(cx, |store, cx| {
                store.save(metadata, cx);
                store.rename_terminal(terminal_id, "Renamed Terminal".into(), cx);
            });
        });

        cx.update(|cx| {
            let store = TerminalMetadataStore::global(cx);
            let metadata = store
                .read(cx)
                .entry(terminal_id)
                .expect("renamed terminal metadata should exist");
            assert_eq!(metadata.custom_title.as_deref(), Some("Renamed Terminal"));
            assert_eq!(metadata.display_title().as_ref(), "⠋ Renamed Terminal");
        });

        cx.update(|cx| {
            TerminalMetadataStore::global(cx).update(cx, |store, cx| {
                store.rename_terminal(terminal_id, "Dev Server".into(), cx);
            });
            let store = TerminalMetadataStore::global(cx);
            let metadata = store
                .read(cx)
                .entry(terminal_id)
                .expect("renamed terminal metadata should exist");
            assert_eq!(metadata.custom_title, None);
            assert_eq!(metadata.display_title().as_ref(), "⠋ Dev Server");
        });
    }

    #[gpui::test]
    async fn test_change_worktree_paths_reindexes_terminal_metadata(cx: &mut TestAppContext) {
        init_test(cx);

        let old_main_paths = PathList::new(&[Path::new("/repo")]);
        let old_folder_paths = PathList::new(&[Path::new("/repo-feature")]);
        let new_main_path = Path::new("/repo");
        let new_folder_path = Path::new("/repo-feature-renamed");
        let new_folder_paths = PathList::new(&[new_folder_path]);
        let metadata = metadata(
            "Dev Server",
            WorktreePaths::from_path_lists(old_main_paths.clone(), old_folder_paths.clone())
                .unwrap(),
        );
        let terminal_id = metadata.terminal_id;

        cx.update(|cx| {
            TerminalMetadataStore::global(cx).update(cx, |store, cx| {
                store.save(metadata, cx);
            });
        });

        cx.update(|cx| {
            TerminalMetadataStore::global(cx).update(cx, |store, cx| {
                store.change_worktree_paths(
                    &old_folder_paths,
                    None,
                    None,
                    |paths| {
                        paths.add_path(new_main_path, new_folder_path);
                        paths.remove_folder_path(Path::new("/repo-feature"));
                    },
                    cx,
                );
            });
        });

        cx.update(|cx| {
            let store = TerminalMetadataStore::global(cx);
            let store = store.read(cx);
            assert!(
                store
                    .entries_for_path(&old_folder_paths, None)
                    .next()
                    .is_none()
            );
            assert_eq!(
                store
                    .entries_for_path(&new_folder_paths, None)
                    .map(|entry| entry.terminal_id)
                    .collect::<Vec<_>>(),
                vec![terminal_id]
            );
            assert_eq!(
                store
                    .entry(terminal_id)
                    .unwrap()
                    .main_worktree_paths()
                    .paths(),
                old_main_paths.paths()
            );
        });
    }
}
