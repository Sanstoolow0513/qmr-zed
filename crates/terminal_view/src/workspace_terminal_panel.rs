use crate::{
    TerminalView,
    terminal_metadata_store::{
        TerminalMetadata, TerminalMetadataStore, compose_terminal_thread_title,
        normalize_terminal_custom_title, terminal_title_without_prefix,
    },
    terminal_notification::{TerminalNotification, TerminalNotificationEvent},
};
use anyhow::Result;
use chrono::{DateTime, Utc};
use collections::HashMap;
use db::kvp::KeyValueStore;
use editor::Editor;
use fs::Fs;
use futures::FutureExt as _;
use gpui::{
    Action, App, AsyncWindowContext, Entity, EventEmitter, ExternalPaths, FocusHandle, Focusable,
    PlatformDisplay, Subscription, Task, TaskExt, WeakEntity, WindowHandle, prelude::*,
};
use project::{Project, ProjectEntryId, WorktreePaths};
use search::{BufferSearchBar, buffer_search::Deploy as DeployBufferSearch};
use serde::{Deserialize, Serialize};
use settings::{Settings, TerminalNotificationDisplay};
use std::{fmt, path::PathBuf, rc::Rc, sync::Arc, time::Duration};
use terminal::Event as TerminalEvent;
use ui::{Tooltip, prelude::*};
use util::ResultExt as _;
use workspace::{
    DraggedSelection, DraggedTab, MultiWorkspace, ToolbarItemView, Workspace, WorkspaceId,
    WorkspaceTerminalSettings,
    dock::{DockPosition, Panel, PanelEvent},
    item::{ItemEvent, ItemHandle},
};

const PANEL_KEY: &str = "workspace_terminal";
const TERMINAL_INIT_COMMAND_STARTUP_TIMEOUT: Duration = Duration::from_secs(5);

gpui::actions!(
    workspace_terminal,
    [
        /// Creates a terminal in the active workspace.
        NewTerminal,
        /// Shows or hides the workspace terminal panel.
        #[action(deprecated_aliases = ["terminal_panel::Toggle"])]
        Toggle,
        /// Toggles focus on the workspace terminal panel.
        #[action(deprecated_aliases = ["terminal_panel::ToggleFocus"])]
        ToggleFocus,
        /// Searches the active workspace terminal.
        ToggleSearch,
        /// Renames the active workspace terminal.
        RenameTerminal,
        /// Closes the active workspace terminal.
        CloseTerminal,
    ]
);

#[derive(Default, Serialize, Deserialize)]
struct SerializedPanel {
    #[serde(default)]
    last_active_terminal_id: Option<String>,
}

pub enum WorkspaceTerminalEvent {
    EntryChanged,
    ActiveViewChanged,
    ActiveViewFocused,
    TerminalCloseRequested { metadata: TerminalMetadata },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TerminalId(uuid::Uuid);
impl TerminalId {
    pub(crate) fn new() -> Self {
        Self(uuid::Uuid::new_v4())
    }

    pub(crate) fn to_key_string(self) -> String {
        self.0.hyphenated().to_string()
    }

    pub fn from_key_string(key: &str) -> anyhow::Result<Self> {
        Ok(Self(uuid::Uuid::parse_str(key)?))
    }
}
impl fmt::Display for TerminalId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}
#[derive(Clone, Debug)]
pub struct WorkspaceTerminalInfo {
    pub id: TerminalId,
    pub title: SharedString,
    pub created_at: DateTime<Utc>,
    pub has_notification: bool,
    pub custom_title: Option<SharedString>,
    pub working_directory: Option<PathBuf>,
}
enum WorkspaceTerminalKind {
    Shell { force_local: bool },
    CommandOutput(SharedString),
}

impl WorkspaceTerminalKind {
    fn is_shell(&self) -> bool {
        matches!(self, Self::Shell { .. })
    }

    fn force_local(&self) -> bool {
        matches!(self, Self::Shell { force_local: true })
    }
}

struct WorkspaceTerminal {
    kind: WorkspaceTerminalKind,
    view: Entity<TerminalView>,
    title_editor: Option<Entity<Editor>>,
    title_editor_initial_title: Option<String>,
    title_editor_subscription: Option<Subscription>,
    last_known_title: String,
    last_known_terminal_title: String,
    working_directory: Option<PathBuf>,
    created_at: DateTime<Utc>,
    has_notification: bool,
    search_bar: Option<Entity<BufferSearchBar>>,
    notification_windows: Vec<WindowHandle<TerminalNotification>>,
    notification_subscriptions: Vec<Subscription>,
    _subscriptions: Vec<Subscription>,
}
impl WorkspaceTerminal {
    fn terminal_title_for_view(view: &TerminalView, cx: &App) -> SharedString {
        let terminal = view.terminal().read(cx);
        if terminal.breadcrumb_text.is_empty() {
            let title = terminal.title(true);
            if title == "Terminal" {
                SharedString::from("")
            } else {
                title.into()
            }
        } else {
            terminal.breadcrumb_text.clone().into()
        }
    }
    fn current_terminal_title(&self, cx: &App) -> SharedString {
        if let WorkspaceTerminalKind::CommandOutput(command) = &self.kind {
            return command.clone();
        }
        let view = self.view.read(cx);
        Self::terminal_title_for_view(view, cx)
    }
    fn terminal_title(&self, cx: &App) -> SharedString {
        let title = self.current_terminal_title(cx);
        if title.is_empty() && !self.last_known_terminal_title.is_empty() {
            SharedString::from(self.last_known_terminal_title.clone())
        } else {
            title
        }
    }
    fn title(&self, cx: &App) -> SharedString {
        let terminal_title = self.terminal_title(cx);
        let custom_title = self.custom_title(cx);
        compose_terminal_thread_title(
            terminal_title.as_ref(),
            custom_title.as_ref().map(|title| title.as_ref()),
        )
    }
    fn editable_title(&self, cx: &App) -> SharedString {
        if let Some(custom_title) = self.custom_title(cx) {
            custom_title
        } else {
            let terminal_title = self.terminal_title(cx);
            SharedString::from(terminal_title_without_prefix(terminal_title.as_ref()).to_string())
        }
    }
    fn refresh_title(&mut self, cx: &mut App) -> bool {
        let terminal_title = self.current_terminal_title(cx);
        let raw_title_changed =
            !terminal_title.is_empty() && self.last_known_terminal_title != terminal_title.as_ref();
        if raw_title_changed {
            self.last_known_terminal_title = terminal_title.to_string();
        }

        let title = self.title(cx);
        let changed = self.last_known_title != title.as_ref();
        if changed {
            self.last_known_title = title.to_string();
        }
        raw_title_changed || changed
    }
    fn refresh_metadata(&mut self, cx: &mut App) -> bool {
        let title_changed = self.refresh_title(cx);
        let current_working_directory = self
            .view
            .read(cx)
            .terminal()
            .read(cx)
            .working_directory()
            .filter(|path| !path.as_os_str().is_empty());
        let working_directory_changed = current_working_directory
            .as_ref()
            .is_some_and(|current| self.working_directory.as_ref() != Some(current));
        if working_directory_changed {
            self.working_directory = current_working_directory;
        }
        title_changed || working_directory_changed
    }
    fn custom_title(&self, cx: &App) -> Option<SharedString> {
        self.view.read(cx).custom_title().map(SharedString::from)
    }
}
pub struct WorkspaceTerminalPanel {
    workspace: WeakEntity<Workspace>,
    workspace_id: Option<WorkspaceId>,
    project: Entity<Project>,
    fs: Arc<dyn Fs>,
    focus_handle: FocusHandle,
    active_terminal: Option<TerminalId>,
    last_active_shell: Option<TerminalId>,
    terminals: HashMap<TerminalId, WorkspaceTerminal>,
    pending_terminal_spawns: std::collections::HashSet<TerminalId>,
    requested_terminal: Option<TerminalId>,
    zoomed: bool,
    pending_serialization: Option<Task<Result<()>>>,
    _subscriptions: Vec<Subscription>,
}

pub fn init(cx: &mut App) {
    crate::terminal_metadata_store::init(cx);
    cx.observe_new(|workspace: &mut Workspace, _, _| {
        workspace.register_action(|ws, _: &NewTerminal, window, cx| {
            WorkspaceTerminalPanel::open_shell(ws, None, false, window, cx)
        });
        workspace.register_action(|ws, _: &workspace::NewWorkspaceTerminal, window, cx| {
            WorkspaceTerminalPanel::open_shell(ws, None, false, window, cx)
        });
        workspace.register_action(|ws, action: &workspace::NewTerminal, window, cx| {
            WorkspaceTerminalPanel::open_shell(ws, None, action.local, window, cx)
        });
        workspace.register_action(|ws, action: &workspace::OpenTerminal, window, cx| {
            WorkspaceTerminalPanel::open_shell(
                ws,
                Some(action.working_directory.clone()),
                action.local,
                window,
                cx,
            )
        });
        workspace.register_action(|ws, _: &Toggle, window, cx| {
            WorkspaceTerminalPanel::with_panel(ws, window, cx, |_, ws, window, cx| {
                if !ws.toggle_panel_focus::<WorkspaceTerminalPanel>(window, cx) {
                    ws.close_panel::<WorkspaceTerminalPanel>(window, cx);
                }
            });
        });
        workspace.register_action(|ws, _: &ToggleFocus, window, cx| {
            WorkspaceTerminalPanel::with_panel(ws, window, cx, |_, ws, window, cx| {
                ws.toggle_panel_focus::<WorkspaceTerminalPanel>(window, cx);
            });
        });
    })
    .detach();
}

impl WorkspaceTerminalPanel {
    pub fn new(workspace: &Workspace, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let project = workspace.project().clone();
        let subscription = cx.subscribe(&project, |this, _, event, cx| match event {
            project::Event::WorktreePathsChanged { old_worktree_paths } => {
                this.move_terminal_paths(old_worktree_paths, cx);
                this.persist_all_terminal_metadata(cx);
            }
            project::Event::WorktreeAdded(_)
            | project::Event::WorktreeRemoved(_)
            | project::Event::WorktreeOrderChanged => {
                this.persist_all_terminal_metadata(cx);
            }
            _ => {}
        });
        cx.on_release(|this, cx| {
            this.dismiss_all_terminal_notifications(cx);
            if let Some(task) = this.pending_serialization.take() {
                task.detach_and_log_err(cx);
            }
        })
        .detach();
        Self {
            workspace: workspace.weak_handle(),
            workspace_id: workspace.database_id(),
            project,
            fs: workspace.app_state().fs.clone(),
            focus_handle: cx.focus_handle(),
            active_terminal: None,
            last_active_shell: None,
            terminals: HashMap::default(),
            pending_terminal_spawns: Default::default(),
            requested_terminal: None,
            zoomed: false,
            pending_serialization: None,
            _subscriptions: vec![subscription],
        }
    }

    pub fn load(
        workspace: WeakEntity<Workspace>,
        cx: AsyncWindowContext,
    ) -> Task<Result<Entity<Self>>> {
        cx.spawn(async move |cx| {
            let workspace_id = workspace.read_with(cx, |workspace, _| workspace.database_id())?;
            let kvp = cx.update(|_, cx| KeyValueStore::global(cx))?;
            let saved = cx
                .background_spawn(async move {
                    let key = workspace_id.map(|id| i64::from(id).to_string());
                    let current = key
                        .as_deref()
                        .and_then(|key| kvp.scoped(PANEL_KEY).read(key).log_err().flatten());
                    let json = current
                        .or_else(|| {
                            key.as_deref().and_then(|key| {
                                kvp.scoped("agent_panel").read(key).log_err().flatten()
                            })
                        })
                        .or_else(|| kvp.read_kvp("agent_panel").log_err().flatten());
                    json.and_then(|json| serde_json::from_str::<SerializedPanel>(&json).log_err())
                        .unwrap_or_default()
                })
                .await;
            let (store, reload) = cx.update(|_, cx| {
                let store = TerminalMetadataStore::global(cx);
                let reload = store.read(cx).reload_task();
                (store, reload)
            })?;
            reload.await;
            if let Some(workspace_id) = workspace_id {
                let (paths, host) = workspace.read_with(cx, |ws, cx| {
                    let project = ws.project().read(cx);
                    (
                        project.worktree_paths(cx),
                        project.remote_connection_options(cx),
                    )
                })?;
                store
                    .update(cx, |store, cx| {
                        store.import_legacy_terminals(workspace_id, paths, host, cx)
                    })
                    .await?;
            }
            workspace.update_in(cx, |workspace, window, cx| {
                if let Some(panel) = workspace.panel::<Self>(cx) {
                    return panel;
                }
                let panel = cx.new(|cx| Self::new(workspace, window, cx));
                workspace.add_panel(panel.clone(), window, cx);
                let metadata = saved
                    .last_active_terminal_id
                    .as_deref()
                    .and_then(|id| TerminalId::from_key_string(id).log_err())
                    .and_then(|id| store.read(cx).entry(id).cloned());
                if let Some(metadata) = metadata.filter(|metadata| {
                    let project = workspace.project().read(cx);
                    metadata.folder_paths() == project.worktree_paths(cx).folder_path_list()
                        && remote::same_remote_connection_identity(
                            metadata.remote_connection.as_ref(),
                            project.remote_connection_options(cx).as_ref(),
                        )
                        && (!metadata.folder_paths().is_empty()
                            || metadata.workspace_id.is_none()
                            || metadata.workspace_id == workspace.database_id())
                }) {
                    panel.update(cx, |panel, cx| {
                        panel.last_active_shell = Some(metadata.terminal_id);
                        panel.restore_terminal(metadata, false, Some(workspace), window, cx)
                    });
                }
                panel
            })
        })
    }

    fn serialize(&mut self, cx: &mut App) {
        let Some(workspace_id) = self.workspace_id else {
            return;
        };
        let saved = SerializedPanel {
            last_active_terminal_id: self.last_active_shell.map(TerminalId::to_key_string),
        };
        let kvp = KeyValueStore::global(cx);
        self.pending_serialization = Some(cx.background_spawn(async move {
            kvp.scoped(PANEL_KEY)
                .write(
                    i64::from(workspace_id).to_string(),
                    serde_json::to_string(&saved)?,
                )
                .await
        }));
    }

    fn set_active_terminal(
        &mut self,
        terminal_id: TerminalId,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_terminal = Some(terminal_id);
        if let Some(terminal) = self.terminals.get(&terminal_id) {
            if focus {
                terminal.view.focus_handle(cx).focus(window, cx);
            }
            if terminal.kind.is_shell() {
                self.last_active_shell = Some(terminal_id);
                self.serialize(cx);
            }
        }
        cx.emit(WorkspaceTerminalEvent::ActiveViewChanged);
        cx.notify();
    }

    pub fn active_terminal_id(&self) -> Option<TerminalId> {
        self.active_terminal
    }

    pub fn visible_terminal_view(&self) -> Option<&Entity<TerminalView>> {
        self.active_terminal
            .and_then(|id| self.terminals.get(&id))
            .map(|terminal| &terminal.view)
    }

    fn terminal_surface_visible(&self, terminal_id: TerminalId) -> bool {
        self.active_terminal == Some(terminal_id)
    }

    pub fn close_terminal(
        &mut self,
        terminal_id: TerminalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_active = self.active_terminal == Some(terminal_id);
        let focus_next = was_active && self.focus_handle.contains_focused(window, cx);
        self.pending_terminal_spawns.remove(&terminal_id);
        if self.requested_terminal == Some(terminal_id) {
            self.requested_terminal = None;
        }
        self.dismiss_terminal_notifications(terminal_id, cx);
        let removed = self.terminals.remove(&terminal_id);
        if removed.is_none_or(|terminal| terminal.kind.is_shell()) {
            TerminalMetadataStore::global(cx).update(cx, |store, cx| store.delete(terminal_id, cx));
        }
        if self.last_active_shell == Some(terminal_id) {
            self.last_active_shell = self
                .terminals
                .iter()
                .filter(|(_, terminal)| terminal.kind.is_shell())
                .max_by_key(|(_, terminal)| terminal.created_at)
                .map(|(id, _)| *id);
        }
        if was_active {
            self.active_terminal = None;
            let next = self
                .terminals
                .iter()
                .max_by_key(|(_, terminal)| terminal.created_at)
                .map(|(id, _)| *id);
            if let Some(next) = next {
                self.activate_terminal(next, focus_next, window, cx);
            }
        }
        self.serialize(cx);
        cx.emit(WorkspaceTerminalEvent::EntryChanged);
        cx.notify();
    }

    fn with_panel(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
        callback: impl FnOnce(Entity<Self>, &mut Workspace, &mut Window, &mut Context<Workspace>)
        + 'static,
    ) {
        if let Some(panel) = workspace.panel::<Self>(cx) {
            callback(panel, workspace, window, cx);
        } else {
            let workspace = cx.weak_entity();
            window
                .spawn(cx, async move |cx| {
                    let panel = Self::load(workspace.clone(), cx.clone()).await?;
                    workspace.update_in(cx, |workspace, window, cx| {
                        callback(panel, workspace, window, cx);
                    })?;
                    anyhow::Ok(())
                })
                .detach_and_log_err(cx);
        }
    }

    fn open_with_panel(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
        open: impl FnOnce(Entity<Self>, &Workspace, bool, &mut Window, &mut App) + 'static,
    ) {
        let original_focus = window.focused(cx);
        Self::with_panel(
            workspace,
            window,
            cx,
            move |panel, workspace, window, cx| {
                let focus_unchanged = window.focused(cx) == original_focus;
                let focus = focus_unchanged && workspace.can_focus_panel(cx);
                open(panel, workspace, focus, window, cx);
                if focus {
                    workspace.focus_panel::<Self>(window, cx);
                } else if focus_unchanged {
                    workspace.open_panel::<Self>(window, cx);
                }
            },
        );
    }

    pub fn open_shell(
        workspace: &mut Workspace,
        cwd: Option<PathBuf>,
        local: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let cwd = cwd.or_else(|| {
            if local && workspace.project().read(cx).is_via_remote_server() {
                None
            } else {
                crate::default_working_directory(workspace, cx)
            }
        });
        Self::open_with_panel(workspace, window, cx, move |panel, _, _, window, cx| {
            panel.update(cx, |panel, cx| panel.new_shell(cwd, local, window, cx));
        });
    }

    pub fn open_saved_terminal(
        workspace: &mut Workspace,
        metadata: TerminalMetadata,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        Self::open_with_panel(
            workspace,
            window,
            cx,
            move |panel, workspace, focus, window, cx| {
                panel.update(cx, |panel, cx| {
                    panel.restore_terminal(metadata, focus, Some(workspace), window, cx)
                });
            },
        );
    }

    fn play_terminal_notification_sound(&self, visible: bool, cx: &mut App) {
        if WorkspaceTerminalSettings::get_global(cx)
            .play_sound_on_bell
            .should_play(visible)
        {
            audio::Audio::play_sound(audio::Sound::AgentDone, cx);
        }
    }
    pub fn new_terminal(
        &mut self,
        workspace: Option<&Workspace>,

        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cwd = self.terminal_working_directory(workspace, cx);
        self.new_shell(cwd, false, window, cx);
    }

    pub fn run_shell_command(
        workspace: &mut Workspace,
        command: String,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if !workspace.project().read(cx).supports_terminal(cx) {
            return;
        }
        Self::with_panel(
            workspace,
            window,
            cx,
            move |panel, workspace, window, cx| {
                let cwd = workspace.project().read(cx).first_project_directory(cx);
                panel.update(cx, |panel, cx| {
                    panel.spawn_terminal(
                        TerminalId::new(),
                        WorkspaceTerminalKind::CommandOutput(command.into()),
                        cwd,
                        None,
                        None,
                        None,
                        true,
                        window,
                        cx,
                    );
                });
                workspace.open_panel::<Self>(window, cx);
            },
        );
    }

    fn new_shell(
        &mut self,
        working_directory: Option<PathBuf>,
        force_local: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.project.read(cx).supports_terminal(cx) {
            return;
        }
        self.spawn_terminal(
            TerminalId::new(),
            WorkspaceTerminalKind::Shell { force_local },
            working_directory,
            None,
            None,
            None,
            true,
            window,
            cx,
        );
    }
    fn terminal_working_directory(
        &self,
        workspace: Option<&Workspace>,
        cx: &App,
    ) -> Option<PathBuf> {
        workspace
            .map(|workspace| crate::default_working_directory(workspace, cx))
            .unwrap_or_else(|| self.default_terminal_working_directory(cx))
    }
    pub fn supports_terminal(&self, cx: &App) -> bool {
        self.project.read(cx).supports_terminal(cx)
    }
    fn spawn_terminal(
        &mut self,
        terminal_id: TerminalId,
        kind: WorkspaceTerminalKind,
        working_directory: Option<PathBuf>,
        custom_title: Option<SharedString>,
        initial_title: Option<SharedString>,
        created_at: Option<DateTime<Utc>>,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pending_terminal_spawns.insert(terminal_id);
        if select {
            self.requested_terminal = Some(terminal_id);
        }
        let terminal_working_directory = working_directory.clone();
        let init_command = match &kind {
            WorkspaceTerminalKind::Shell { .. } => WorkspaceTerminalSettings::get_global(cx)
                .init_command
                .clone()
                .filter(|command| !command.trim().is_empty()),
            WorkspaceTerminalKind::CommandOutput(_) => None,
        };
        let terminal_task = self.project.update(cx, |project, cx| match &kind {
            WorkspaceTerminalKind::Shell { force_local } => {
                project.create_shell_at(working_directory, *force_local, cx)
            }
            WorkspaceTerminalKind::CommandOutput(command) => {
                project.create_command_terminal(command.to_string(), working_directory, cx)
            }
        });
        let workspace = self.workspace.clone();
        let project = self.project.downgrade();

        cx.spawn_in(window, async move |this, cx| {
            let terminal = match terminal_task.await {
                Ok(terminal) => terminal,
                Err(error) => {
                    log::error!("failed to spawn workspace terminal: {error:#}");
                    workspace
                        .update(cx, |workspace, cx| workspace.show_error(error, cx))
                        .log_err();
                    this.update(cx, |this, cx| {
                        if this.pending_terminal_spawns.remove(&terminal_id) {
                            cx.notify();
                        }
                    })
                    .log_err();
                    return anyhow::Ok(());
                }
            };
            this.update_in(cx, |this, window, cx| {
                if !this.pending_terminal_spawns.contains(&terminal_id) {
                    return;
                }
                let select = select && this.requested_terminal == Some(terminal_id);
                let focus = select
                    && kind.is_shell()
                    && (this.focus_handle.is_focused(window)
                        || this.activation_focus_handle(cx).is_focused(window))
                    && workspace.upgrade().is_some_and(|workspace| {
                        workspace.read(cx).can_focus_panel(cx) && Self::is_visible(&workspace, cx)
                    });
                let terminal_for_init_command = terminal.clone();
                let terminal_view = cx.new(|cx| {
                    let mut view = TerminalView::new(terminal, workspace, project, window, cx);
                    view.set_show_workspace_actions(false, cx);
                    view
                });
                this.insert_terminal(
                    terminal_id,
                    kind,
                    terminal_view,
                    terminal_working_directory,
                    custom_title,
                    initial_title,
                    created_at,
                    select,
                    focus,
                    window,
                    cx,
                );
                Self::write_terminal_init_command(&terminal_for_init_command, init_command, cx);
            })?;
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
    }
    fn write_terminal_init_command(
        terminal: &Entity<terminal::Terminal>,
        init_command: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(command) = init_command else {
            return;
        };

        if !terminal.read(cx).is_pty() {
            terminal.update(cx, |terminal, _| {
                terminal.write_init_command(Self::terminal_init_command_input(command))
            });
            return;
        }

        let startup = terminal.update(cx, |terminal, _| {
            terminal.start_init_command_startup_handshake()
        });

        let terminal = terminal.downgrade();
        cx.spawn(async move |_this, cx| {
            // Fall back to the timeout so the init command is still delivered if
            // the shell never echoes the marker.
            let timeout = cx
                .background_executor()
                .timer(TERMINAL_INIT_COMMAND_STARTUP_TIMEOUT);
            futures::select_biased! {
                _ = startup.fuse() => {}
                _ = timeout.fuse() => {}
            }

            let input = Self::terminal_init_command_input(command);
            if let Err(error) = terminal.update(cx, move |terminal, cx| {
                if !terminal.write_init_command_after_startup(input, cx) {
                    log::debug!(
                        "skipping terminal init command because the terminal is no longer eligible"
                    );
                }
            }) {
                log::debug!("skipping terminal init command because the terminal closed: {error}");
            }
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
    }
    fn terminal_init_command_input(command: String) -> Vec<u8> {
        let mut input = command.into_bytes();
        // CR, not "\r\n": "\r\n" puts PowerShell into continuation
        // mode (same convention as the activation-script writes in
        // `TerminalBuilder::new`).
        input.push(b'\x0d');
        input
    }
    fn insert_terminal(
        &mut self,
        terminal_id: TerminalId,
        kind: WorkspaceTerminalKind,
        terminal_view: Entity<TerminalView>,
        working_directory: Option<PathBuf>,
        custom_title: Option<SharedString>,
        initial_title: Option<SharedString>,
        created_at: Option<DateTime<Utc>>,
        select: bool,
        focus: bool,

        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(custom_title) = custom_title {
            terminal_view.update(cx, |terminal_view, cx| {
                terminal_view.set_custom_title(Some(custom_title.to_string()), cx);
            });
        }
        let terminal_entity = terminal_view.read(cx).terminal().clone();
        let view_subscription = cx.subscribe(
            &terminal_view,
            move |this, _terminal_view, event: &ItemEvent, cx| match event {
                ItemEvent::UpdateTab | ItemEvent::UpdateBreadcrumbs => {
                    this.refresh_terminal_metadata(terminal_id, cx);
                }
                ItemEvent::CloseItem | ItemEvent::Edit => {}
            },
        );
        // Listen on the underlying `Terminal` entity for shell-driven metadata
        // changes and bell.
        let close_on_shell_exit = kind.is_shell();
        let terminal_subscription = cx.subscribe_in(
            &terminal_entity,
            window,
            move |this, _terminal, event: &TerminalEvent, window, cx| match event {
                TerminalEvent::TitleChanged
                | TerminalEvent::Wakeup
                | TerminalEvent::BreadcrumbsChanged => {
                    this.refresh_terminal_metadata(terminal_id, cx);
                }
                TerminalEvent::Bell => this.mark_terminal_notification(terminal_id, window, cx),
                TerminalEvent::CloseTerminal => {
                    if close_on_shell_exit {
                        this.close_terminal(terminal_id, window, cx);
                    }
                }
                TerminalEvent::BlinkChanged(_)
                | TerminalEvent::OutputReplaced
                | TerminalEvent::SelectionsChanged
                | TerminalEvent::NewNavigationTarget(_)
                | TerminalEvent::Open(_) => {}
            },
        );
        let focus_subscription = cx.on_focus_in(
            &terminal_view.focus_handle(cx),
            window,
            move |this, _, cx| {
                this.acknowledge_terminal_notification(terminal_id, cx);
                cx.emit(WorkspaceTerminalEvent::ActiveViewFocused);
                cx.notify();
            },
        );

        let last_known_terminal_title = initial_title
            .map(|title| title.to_string())
            .unwrap_or_default();
        let mut terminal = WorkspaceTerminal {
            kind,
            view: terminal_view,
            title_editor: None,
            title_editor_initial_title: None,
            title_editor_subscription: None,
            last_known_title: last_known_terminal_title.clone(),
            last_known_terminal_title,
            working_directory,
            created_at: created_at.unwrap_or_else(Utc::now),
            has_notification: false,
            search_bar: None,
            notification_windows: Vec::new(),
            notification_subscriptions: Vec::new(),
            _subscriptions: vec![view_subscription, terminal_subscription, focus_subscription],
        };
        self.pending_terminal_spawns.remove(&terminal_id);
        terminal.refresh_metadata(cx);
        self.terminals.insert(terminal_id, terminal);
        self.persist_terminal_metadata(terminal_id, cx);
        if select {
            self.set_active_terminal(terminal_id, focus, window, cx);
        }
        cx.emit(WorkspaceTerminalEvent::EntryChanged);
        cx.notify();
    }
    pub fn activate_terminal(
        &mut self,
        terminal_id: TerminalId,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.requested_terminal = Some(terminal_id);
        if !self.terminals.contains_key(&terminal_id) {
            return;
        }
        self.acknowledge_terminal_notification(terminal_id, cx);
        self.set_active_terminal(terminal_id, focus, window, cx);
    }

    fn acknowledge_terminal_notification(
        &mut self,
        terminal_id: TerminalId,
        cx: &mut Context<Self>,
    ) {
        let Some(terminal) = self.terminals.get_mut(&terminal_id) else {
            return;
        };
        let had_notification = terminal.has_notification;
        terminal.has_notification = false;
        self.dismiss_terminal_notifications(terminal_id, cx);
        if had_notification {
            cx.emit(WorkspaceTerminalEvent::EntryChanged);
            cx.notify();
        }
    }

    fn refresh_terminal_metadata(&mut self, terminal_id: TerminalId, cx: &mut Context<Self>) {
        if let Some(terminal) = self.terminals.get_mut(&terminal_id)
            && terminal.refresh_metadata(cx)
        {
            self.persist_terminal_metadata(terminal_id, cx);
            cx.emit(WorkspaceTerminalEvent::EntryChanged);
            cx.notify();
        }
    }
    fn move_terminal_paths(&self, old_paths: &WorktreePaths, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        if project.is_via_collab() {
            return;
        }
        let new_paths = project.worktree_paths(cx);
        let remote_connection = project.remote_connection_options(cx);
        let old_folder_paths = old_paths.folder_path_list();
        let added_pairs: Vec<_> = new_paths
            .ordered_pairs()
            .filter(|(main_path, folder_path)| {
                !old_paths.ordered_pairs().any(|(old_main, old_folder)| {
                    old_main == *main_path && old_folder == *folder_path
                })
            })
            .map(|(main_path, folder_path)| (main_path.clone(), folder_path.clone()))
            .collect();
        let removed_folder_paths: Vec<_> = old_folder_paths
            .paths()
            .iter()
            .filter(|path| !new_paths.folder_path_list().paths().contains(path))
            .cloned()
            .collect();
        if added_pairs.is_empty() && removed_folder_paths.is_empty() {
            return;
        }
        TerminalMetadataStore::global(cx).update(cx, |store, cx| {
            store.change_worktree_paths(
                old_folder_paths,
                self.workspace_id,
                remote_connection.as_ref(),
                |paths| {
                    for (main_path, folder_path) in &added_pairs {
                        paths.add_path(main_path, folder_path);
                    }
                    for path in &removed_folder_paths {
                        paths.remove_folder_path(path);
                    }
                },
                cx,
            );
        });
    }

    fn persist_all_terminal_metadata(&self, cx: &mut Context<Self>) {
        let terminal_ids = self.terminals.keys().copied().collect::<Vec<_>>();
        for terminal_id in terminal_ids {
            self.persist_terminal_metadata(terminal_id, cx);
        }
    }
    fn persist_terminal_metadata(&self, terminal_id: TerminalId, cx: &mut Context<Self>) {
        if self
            .terminals
            .get(&terminal_id)
            .is_none_or(|terminal| !terminal.kind.is_shell())
        {
            return;
        }
        let Some(store) = TerminalMetadataStore::try_global(cx) else {
            return;
        };
        let Some(metadata) = self.terminal_metadata(terminal_id, cx) else {
            return;
        };
        store.update(cx, |store, cx| {
            store.save(metadata, cx);
        });
    }
    pub fn terminal_metadata(&self, terminal_id: TerminalId, cx: &App) -> Option<TerminalMetadata> {
        let terminal = self.terminals.get(&terminal_id)?;
        let project = self.project.read(cx);
        Some(TerminalMetadata {
            force_local: terminal.kind.force_local(),
            workspace_id: self.workspace_id,
            terminal_id,
            title: terminal.terminal_title(cx),
            custom_title: terminal.custom_title(cx),
            created_at: terminal.created_at,
            worktree_paths: project.worktree_paths(cx),
            remote_connection: project.remote_connection_options(cx),
            working_directory: terminal.working_directory.clone(),
        })
    }
    pub fn restore_terminal(
        &mut self,
        metadata: TerminalMetadata,
        focus: bool,

        workspace: Option<&Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending_terminal_spawns.contains(&metadata.terminal_id) {
            self.requested_terminal = Some(metadata.terminal_id);
            return;
        }
        if self.has_terminal(metadata.terminal_id) {
            self.activate_terminal(metadata.terminal_id, focus, window, cx);
            return;
        }

        if !self.supports_terminal(cx) {
            return;
        }

        let working_directory = self.terminal_restore_working_directory(&metadata, workspace, cx);
        let initial_title = Self::terminal_restore_initial_title(&metadata);
        self.spawn_terminal(
            metadata.terminal_id,
            WorkspaceTerminalKind::Shell {
                force_local: metadata.force_local,
            },
            working_directory,
            metadata.custom_title.clone(),
            initial_title,
            Some(metadata.created_at),
            true,
            window,
            cx,
        );
    }
    fn terminal_restore_working_directory(
        &self,
        metadata: &TerminalMetadata,
        workspace: Option<&Workspace>,
        cx: &App,
    ) -> Option<PathBuf> {
        if let Some(directory) = &metadata.working_directory
            && !directory.as_os_str().is_empty()
        {
            return Some(directory.clone());
        }

        if metadata.force_local && self.project.read(cx).is_via_remote_server() {
            return None;
        }
        if let Some(workspace) = workspace {
            return crate::default_working_directory(workspace, cx);
        }

        self.default_terminal_working_directory(cx)
    }
    fn terminal_restore_initial_title(metadata: &TerminalMetadata) -> Option<SharedString> {
        (!metadata.title.is_empty()).then(|| metadata.title.clone())
    }
    pub fn edit_terminal_title(
        &mut self,
        terminal_id: TerminalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(terminal) = self.terminals.get_mut(&terminal_id) else {
            return;
        };

        if let Some(title_editor) = terminal.title_editor.as_ref() {
            title_editor.focus_handle(cx).focus(window, cx);
            return;
        }

        let title = terminal.editable_title(cx).to_string();
        let title_editor_initial_title = title.clone();
        let title_editor = cx.new(|cx| {
            let mut editor = Editor::single_line(window, cx);
            editor.set_text(title, window, cx);
            editor
        });
        let title_editor_subscription = cx.subscribe_in(
            &title_editor,
            window,
            move |this, title_editor, event: &editor::EditorEvent, window, cx| {
                this.handle_terminal_title_editor_event(
                    terminal_id,
                    title_editor,
                    event,
                    window,
                    cx,
                );
            },
        );
        title_editor.update(cx, |editor, cx| {
            editor.select_all(&editor::actions::SelectAll, window, cx);
            editor.focus_handle(cx).focus(window, cx);
        });
        terminal.title_editor = Some(title_editor);
        terminal.title_editor_initial_title = Some(title_editor_initial_title);
        terminal.title_editor_subscription = Some(title_editor_subscription);
        cx.notify();
    }
    fn stop_editing_terminal_title(
        &mut self,
        terminal_id: TerminalId,
        focus_terminal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(terminal) = self.terminals.get_mut(&terminal_id) else {
            return;
        };
        let terminal_view = terminal.view.clone();
        terminal.title_editor = None;
        terminal.title_editor_initial_title = None;
        terminal.title_editor_subscription = None;
        let title_changed = terminal.refresh_title(cx);

        if focus_terminal {
            terminal_view.focus_handle(cx).focus(window, cx);
        }
        if title_changed {
            cx.emit(WorkspaceTerminalEvent::EntryChanged);
        }
        cx.notify();
    }
    fn handle_terminal_title_editor_event(
        &mut self,
        terminal_id: TerminalId,
        title_editor: &Entity<Editor>,
        event: &editor::EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            editor::EditorEvent::BufferEdited => {
                if !title_editor.read(cx).is_focused(window) {
                    return;
                }
                let Some((terminal_view, initial_title, terminal_title)) =
                    self.terminals.get(&terminal_id).and_then(|terminal| {
                        terminal
                            .title_editor
                            .as_ref()
                            .is_some_and(|current_editor| current_editor == title_editor)
                            .then(|| {
                                (
                                    terminal.view.clone(),
                                    terminal.title_editor_initial_title.clone(),
                                    terminal.terminal_title(cx),
                                )
                            })
                    })
                else {
                    return;
                };
                let new_title = title_editor.read(cx).text(cx);
                if initial_title.as_deref() == Some(new_title.as_str()) {
                    return;
                }
                let custom_title = normalize_terminal_custom_title(
                    terminal_title.as_ref(),
                    SharedString::from(new_title),
                );

                cx.defer(move |cx| {
                    terminal_view.update(cx, |terminal_view, cx| {
                        terminal_view
                            .set_custom_title(custom_title.map(|title| title.to_string()), cx);
                    });
                });
            }
            editor::EditorEvent::Blurred => {
                if self
                    .terminals
                    .get(&terminal_id)
                    .and_then(|terminal| terminal.title_editor.as_ref())
                    .is_some_and(|current_editor| current_editor == title_editor)
                {
                    self.stop_editing_terminal_title(terminal_id, false, window, cx);
                }
            }
            _ => {}
        }
    }
    fn mark_terminal_notification(
        &mut self,
        terminal_id: TerminalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_terminal_visible(terminal_id, window, cx) {
            return;
        }
        let newly_notified = {
            let Some(terminal) = self.terminals.get_mut(&terminal_id) else {
                return;
            };
            if terminal.has_notification {
                false
            } else {
                terminal.has_notification = true;
                true
            }
        };
        if newly_notified {
            cx.emit(WorkspaceTerminalEvent::EntryChanged);
            cx.notify();

            self.play_terminal_notification_sound(
                self.terminal_status_visible(terminal_id, window, cx),
                cx,
            );
            self.show_terminal_notification(terminal_id, window, cx);
        }
    }
    fn show_terminal_notification(
        &mut self,
        terminal_id: TerminalId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(terminal) = self.terminals.get(&terminal_id) else {
            return;
        };
        if !terminal.notification_windows.is_empty() {
            return;
        }
        let title = terminal.title(cx);
        if self.terminal_status_visible(terminal_id, window, cx) {
            return;
        }
        let settings = WorkspaceTerminalSettings::get_global(cx);
        match settings.notify_on_bell {
            TerminalNotificationDisplay::PrimaryScreen => {
                window.request_attention();
                if let Some(primary) = cx.primary_display() {
                    self.pop_up_terminal_notification(terminal_id, &title, primary, window, cx);
                }
            }
            TerminalNotificationDisplay::AllScreens => {
                window.request_attention();
                for screen in cx.displays() {
                    self.pop_up_terminal_notification(terminal_id, &title, screen, window, cx);
                }
            }
            TerminalNotificationDisplay::Never => {}
        }
    }
    fn pop_up_terminal_notification(
        &mut self,
        terminal_id: TerminalId,
        title: &SharedString,
        screen: Rc<dyn PlatformDisplay>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = TerminalNotification::window_options(screen, cx);
        let project_name = self.workspace.upgrade().and_then(|workspace| {
            workspace
                .read(cx)
                .project()
                .read(cx)
                .visible_worktrees(cx)
                .next()
                .map(|worktree| worktree.read(cx).root_name_str().to_string())
        });
        let title = title.clone();
        let Ok(screen_window) = cx.open_window(options, |_window, cx| {
            cx.new(|_cx| TerminalNotification::new(title, None, IconName::Terminal, project_name))
        }) else {
            return;
        };
        let Ok(pop_up) = screen_window.entity(cx) else {
            return;
        };

        let event_subscription = cx.subscribe_in(&pop_up, window, {
            move |this, _, event: &TerminalNotificationEvent, window, cx| match event {
                TerminalNotificationEvent::Accepted => {
                    let Some(handle) = window.window_handle().downcast::<MultiWorkspace>() else {
                        log::error!("root view should be a MultiWorkspace");
                        return;
                    };
                    cx.activate(true);

                    let workspace = this.workspace.clone();
                    cx.defer(move |cx| {
                        handle
                            .update(cx, |multi_workspace, window, cx| {
                                window.activate_window();

                                let Some(workspace) = workspace.upgrade() else {
                                    return;
                                };
                                multi_workspace.activate(workspace.clone(), None, window, cx);

                                workspace.update(cx, |workspace, cx| {
                                    workspace.reveal_panel::<WorkspaceTerminalPanel>(window, cx);
                                    if let Some(panel) =
                                        workspace.panel::<WorkspaceTerminalPanel>(cx)
                                    {
                                        panel.update(cx, |panel, cx| {
                                            panel.activate_terminal(terminal_id, true, window, cx);
                                        });
                                    }
                                    workspace.focus_panel::<WorkspaceTerminalPanel>(window, cx);
                                });
                            })
                            .log_err();
                    });

                    this.dismiss_terminal_notifications(terminal_id, cx);
                }
                TerminalNotificationEvent::Dismissed => {
                    this.dismiss_terminal_notifications(terminal_id, cx);
                }
            }
        });

        let pop_up_weak = pop_up.downgrade();
        let window_activation_subscription = cx.observe_window_activation(window, {
            let pop_up_weak = pop_up_weak.clone();
            move |this, window, cx| {
                this.dismiss_terminal_pop_up_if_visible(terminal_id, &pop_up_weak, window, cx);
            }
        });

        let multi_workspace_subscription = {
            let pop_up_weak = pop_up_weak.clone();
            window.root::<MultiWorkspace>().flatten().map(|mw| {
                cx.observe_in(&mw, window, move |this, _, window, cx| {
                    this.dismiss_terminal_pop_up_if_visible(terminal_id, &pop_up_weak, window, cx);
                })
            })
        };

        let this_panel = cx.entity();
        let panel_subscription = cx.subscribe_in(&this_panel, window, {
            move |this, _, event: &WorkspaceTerminalEvent, window, cx| match event {
                WorkspaceTerminalEvent::ActiveViewChanged
                | WorkspaceTerminalEvent::ActiveViewFocused => {
                    this.dismiss_terminal_pop_up_if_visible(terminal_id, &pop_up_weak, window, cx);
                }
                WorkspaceTerminalEvent::EntryChanged
                | WorkspaceTerminalEvent::TerminalCloseRequested { .. } => {}
            }
        });

        let Some(terminal) = self.terminals.get_mut(&terminal_id) else {
            screen_window
                .update(cx, |_, window, _| window.remove_window())
                .ok();
            return;
        };
        terminal.notification_windows.push(screen_window);
        terminal.notification_subscriptions.push(event_subscription);
        terminal
            .notification_subscriptions
            .push(window_activation_subscription);
        terminal.notification_subscriptions.push(panel_subscription);
        if let Some(subscription) = multi_workspace_subscription {
            terminal.notification_subscriptions.push(subscription);
        }
    }
    fn dismiss_terminal_notifications(&mut self, terminal_id: TerminalId, cx: &mut App) {
        let Some(terminal) = self.terminals.get_mut(&terminal_id) else {
            return;
        };
        let windows = std::mem::take(&mut terminal.notification_windows);
        terminal.notification_subscriptions.clear();
        for window in windows {
            window
                .update(cx, |_, window, _| {
                    window.remove_window();
                })
                .ok();
        }
    }
    fn dismiss_all_terminal_notifications(&mut self, cx: &mut App) {
        let terminal_ids = self.terminals.keys().copied().collect::<Vec<_>>();
        for terminal_id in terminal_ids {
            self.dismiss_terminal_notifications(terminal_id, cx);
        }
    }
    fn active_terminal_visible(&self, terminal_id: TerminalId, window: &Window, cx: &App) -> bool {
        if !window.is_window_active() {
            return false;
        }
        if !self.terminal_surface_visible(terminal_id) {
            return false;
        }
        let Some(workspace) = self.workspace.upgrade() else {
            return false;
        };
        if let Some(multi_workspace) = window.root::<MultiWorkspace>().flatten() {
            let multi_workspace = multi_workspace.read(cx);
            if multi_workspace.workspace() != &workspace {
                return false;
            }
        }
        WorkspaceTerminalPanel::is_visible(&workspace, cx)
    }
    fn terminal_status_visible(&self, terminal_id: TerminalId, window: &Window, cx: &App) -> bool {
        if !window.is_window_active() {
            return false;
        }

        if let Some(multi_workspace) = window.root::<MultiWorkspace>().flatten() {
            let multi_workspace = multi_workspace.read(cx);
            if multi_workspace.sidebar_open() && multi_workspace.is_terminal_list_view_active(cx) {
                return true;
            }

            let Some(workspace) = self.workspace.upgrade() else {
                return false;
            };

            return multi_workspace.workspace() == &workspace
                && self.terminal_surface_visible(terminal_id)
                && WorkspaceTerminalPanel::is_visible(&workspace, cx);
        }

        self.workspace.upgrade().is_some_and(|workspace| {
            self.terminal_surface_visible(terminal_id)
                && WorkspaceTerminalPanel::is_visible(&workspace, cx)
        })
    }
    fn dismiss_terminal_pop_up_if_visible(
        &mut self,
        terminal_id: TerminalId,
        pop_up: &WeakEntity<TerminalNotification>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.terminal_status_visible(terminal_id, window, cx) {
            return;
        }
        if self.active_terminal_visible(terminal_id, window, cx)
            && let Some(terminal) = self.terminals.get_mut(&terminal_id)
            && terminal.has_notification
        {
            terminal.has_notification = false;
            cx.emit(WorkspaceTerminalEvent::EntryChanged);
            cx.notify();
        }
        if let Some(pop_up) = pop_up.upgrade() {
            pop_up.update(cx, |notification, cx| {
                notification.dismiss(cx);
            });
        }
    }
    fn default_terminal_working_directory(&self, cx: &App) -> Option<PathBuf> {
        // Reuse the workspace-based helper so behavior matches the regular
        // terminal panel (e.g. `WorkingDirectory::FirstProjectDirectory` falling
        // back to a file's parent directory when the worktree root is a file).
        self.workspace
            .upgrade()
            .and_then(|workspace| crate::default_working_directory(workspace.read(cx), cx))
    }
    pub fn has_terminal(&self, terminal_id: TerminalId) -> bool {
        self.terminals.contains_key(&terminal_id)
    }
    #[cfg(windows)]
    pub fn local_terminal_process(
        &self,
        terminal_id: TerminalId,
        cx: &App,
    ) -> Option<(gpui::EntityId, u32)> {
        let terminal = self.terminals.get(&terminal_id)?;
        if !terminal.kind.force_local() && !self.project.read(cx).is_local() {
            return None;
        }
        let entity = terminal.view.read(cx).terminal();
        let process = entity.read(cx);
        if !process.has_active_pty_resources() {
            return None;
        }
        let shell_pid = process.pid_getter()?.fallback_pid().as_u32();
        Some((entity.entity_id(), shell_pid))
    }
    pub fn has_pending_terminal(&self, terminal_id: TerminalId) -> bool {
        self.pending_terminal_spawns.contains(&terminal_id)
    }
    pub fn rename_terminal(
        &mut self,
        terminal_id: TerminalId,
        title: SharedString,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(terminal) = self.terminals.get(&terminal_id) else {
            return false;
        };
        let terminal_title = terminal.terminal_title(cx);
        let custom_title = normalize_terminal_custom_title(terminal_title.as_ref(), title);
        let terminal_view = terminal.view.clone();
        cx.defer(move |cx| {
            terminal_view.update(cx, |terminal_view, cx| {
                terminal_view.set_custom_title(custom_title.map(|title| title.to_string()), cx);
            });
        });
        true
    }
    pub fn terminals(&self, cx: &App) -> Vec<WorkspaceTerminalInfo> {
        self.terminals
            .iter()
            .map(|(id, terminal)| WorkspaceTerminalInfo {
                id: *id,
                title: terminal.title(cx),
                created_at: terminal.created_at,
                has_notification: terminal.has_notification,
                custom_title: terminal.custom_title(cx),
                working_directory: terminal.working_directory.clone(),
            })
            .collect()
    }

    pub fn is_visible(workspace: &Entity<Workspace>, cx: &App) -> bool {
        let workspace_read = workspace.read(cx);

        workspace_read
            .panel::<WorkspaceTerminalPanel>(cx)
            .map(|panel| {
                let panel_id = Entity::entity_id(&panel);

                workspace_read.all_docks().iter().any(|dock| {
                    dock.read(cx)
                        .visible_panel()
                        .is_some_and(|visible_panel| visible_panel.panel_id() == panel_id)
                })
            })
            .unwrap_or(false)
    }
    fn toggle_terminal_thread_search(
        &mut self,
        _: &ToggleSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(terminal) = self
            .active_terminal_id()
            .and_then(|terminal_id| self.terminals.get_mut(&terminal_id))
        else {
            cx.propagate();
            return;
        };

        let terminal_view = terminal.view.clone();
        let search_bar = terminal
            .search_bar
            .get_or_insert_with(|| cx.new(|cx| BufferSearchBar::new(None, window, cx)))
            .clone();
        let deployed = search_bar.update(cx, |search_bar, cx| {
            let terminal_item: &dyn ItemHandle = &terminal_view;
            search_bar.set_active_pane_item(Some(terminal_item), window, cx);
            search_bar.deploy(&DeployBufferSearch::find(), None, window, cx)
        });
        if deployed {
            cx.stop_propagation();
        } else {
            cx.propagate();
        }
    }
}
impl EventEmitter<WorkspaceTerminalEvent> for WorkspaceTerminalPanel {}
impl EventEmitter<PanelEvent> for WorkspaceTerminalPanel {}
impl Focusable for WorkspaceTerminalPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
impl Panel for WorkspaceTerminalPanel {
    fn activation_priority(&self) -> u32 {
        0
    }
    fn persistent_name() -> &'static str {
        "WorkspaceTerminalPanel"
    }
    fn panel_key() -> &'static str {
        PANEL_KEY
    }
    fn activation_focus_handle(&self, cx: &App) -> FocusHandle {
        self.visible_terminal_view()
            .map_or_else(|| self.focus_handle.clone(), |view| view.focus_handle(cx))
    }
    fn position(&self, _: &Window, cx: &App) -> DockPosition {
        match WorkspaceTerminalSettings::get_global(cx).dock {
            settings::DockPosition::Right => DockPosition::Right,
            _ => DockPosition::Left,
        }
    }
    fn position_is_valid(&self, position: DockPosition) -> bool {
        position != DockPosition::Bottom
    }
    fn set_position(&mut self, position: DockPosition, _: &mut Window, cx: &mut Context<Self>) {
        settings::update_settings_file(self.fs.clone(), cx, move |settings, _| {
            settings.workspace_terminal.get_or_insert_default().dock = Some(position.into())
        });
    }
    fn default_size(&self, _: &Window, cx: &App) -> Pixels {
        WorkspaceTerminalSettings::get_global(cx).default_width
    }
    fn min_size(&self, _: &Window, _: &App) -> Option<Pixels> {
        Some(px(300.0))
    }
    fn supports_flexible_size(&self) -> bool {
        true
    }
    fn expands_into_empty_center(&self) -> bool {
        true
    }
    fn keeps_workspace_open(&self, cx: &App) -> bool {
        if !self.terminals.is_empty() || !self.pending_terminal_spawns.is_empty() {
            return true;
        }
        let Some(workspace_id) = self.workspace_id else {
            return false;
        };
        let project = self.project.read(cx);
        TerminalMetadataStore::try_global(cx).is_some_and(|store| {
            store
                .read(cx)
                .entries_for_path(
                    project.worktree_paths(cx).folder_path_list(),
                    project.remote_connection_options(cx).as_ref(),
                )
                .any(|terminal| terminal.workspace_id == Some(workspace_id))
        })
    }
    fn has_flexible_size(&self, _: &Window, cx: &App) -> bool {
        WorkspaceTerminalSettings::get_global(cx).flexible
    }
    fn set_flexible_size(&mut self, flexible: bool, _: &mut Window, cx: &mut Context<Self>) {
        settings::update_settings_file(self.fs.clone(), cx, move |settings, _| {
            settings.workspace_terminal.get_or_insert_default().flexible = Some(flexible)
        });
    }
    fn icon(&self, _: &Window, _: &App) -> Option<IconName> {
        Some(IconName::Terminal)
    }
    fn icon_tooltip(&self, _: &Window, cx: &App) -> Option<&'static str> {
        Some(i18n::static_text("Workspace Terminals", cx))
    }
    fn toggle_action(&self) -> Box<dyn Action> {
        Box::new(Toggle)
    }
    fn is_zoomed(&self, _: &Window, _: &App) -> bool {
        self.zoomed
    }
    fn set_zoomed(&mut self, zoomed: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.zoomed = zoomed;
        cx.notify();
    }
}

impl Render for WorkspaceTerminalPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let terminal_id = self.active_terminal;
        let active = terminal_id.and_then(|id| self.terminals.get(&id));
        let title_editor = active.and_then(|terminal| terminal.title_editor.clone());
        let title = active.map_or_else(
            || SharedString::from("Terminal"),
            |terminal| terminal.title(cx),
        );
        let view = active.map(|terminal| terminal.view.clone());
        let search_bar = active.and_then(|terminal| terminal.search_bar.clone());
        let shell = active
            .filter(|terminal| terminal.kind.is_shell() && !terminal.view.read(cx).is_read_only());
        let local_project = self.project.read(cx).is_local();
        let accepts_project_paths =
            shell.is_some_and(|terminal| local_project || !terminal.kind.force_local());
        let accepts_external_paths =
            shell.is_some_and(|terminal| local_project || terminal.kind.force_local());
        v_flex()
            .key_context("WorkspaceTerminal")
            .track_focus(&self.focus_handle)
            .size_full()
            .on_action(cx.listener(Self::toggle_terminal_thread_search))
            .on_action(cx.listener(|this, _: &RenameTerminal, window, cx| {
                if let Some(id) = this.active_terminal {
                    this.edit_terminal_title(id, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseTerminal, window, cx| {
                if let Some(id) = this.active_terminal {
                    this.close_terminal(id, window, cx);
                }
            }))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_none()
                    .px_2()
                    .h(px(32.))
                    .gap_2()
                    .bg(cx.theme().colors().toolbar_background)
                    .border_b_1()
                    .border_color(cx.theme().colors().border)
                    .child(Icon::new(IconName::Terminal).size(IconSize::Medium))
                    .child(
                        div()
                            .id("workspace-terminal-title")
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(id) = terminal_id {
                                    this.edit_terminal_title(id, window, cx);
                                }
                            }))
                            .on_action(cx.listener(move |this, _: &menu::Confirm, window, cx| {
                                if let Some(id) = terminal_id {
                                    this.stop_editing_terminal_title(id, true, window, cx);
                                }
                            }))
                            .on_action(cx.listener(
                                move |this, _: &editor::actions::Cancel, window, cx| {
                                    if let Some(id) = terminal_id {
                                        this.stop_editing_terminal_title(id, false, window, cx);
                                    }
                                },
                            ))
                            .map(|this| {
                                if let Some(editor) = title_editor {
                                    this.child(editor)
                                } else {
                                    this.child(Label::new(title).truncate())
                                }
                            }),
                    )
                    .child(
                        IconButton::new("new-workspace-terminal", IconName::Plus)
                            .icon_size(IconSize::Medium)
                            .size(ButtonSize::Medium)
                            .width(px(28.))
                            .tooltip(Tooltip::localized_text("New Terminal"))
                            .disabled(
                                !self.supports_terminal(cx)
                                    || !self.pending_terminal_spawns.is_empty(),
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this
                                    .workspace
                                    .upgrade()
                                    .is_some_and(|workspace| workspace.read(cx).can_focus_panel(cx))
                                {
                                    this.activation_focus_handle(cx).focus(window, cx);
                                }
                                this.new_terminal(None, window, cx)
                            })),
                    )
                    .child(
                        IconButton::new("hide-workspace-terminal", IconName::GenericMinimize)
                            .icon_size(IconSize::Medium)
                            .size(ButtonSize::Medium)
                            .width(px(28.))
                            .aria_label(i18n::text("Hide Terminal Panel", cx))
                            .tooltip(Tooltip::localized_text("Hide Terminal Panel"))
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(PanelEvent::Close);
                            })),
                    )
                    .child(
                        IconButton::new("close-workspace-terminal", IconName::Close)
                            .icon_size(IconSize::Medium)
                            .size(ButtonSize::Medium)
                            .width(px(28.))
                            .tooltip(Tooltip::localized_text("Close Terminal"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(id) = terminal_id {
                                    this.close_terminal(id, window, cx);
                                }
                            })),
                    ),
            )
            .when_some(search_bar, |this, search_bar| {
                this.when(!search_bar.read(cx).is_dismissed(), |this| {
                    this.child(search_bar)
                })
            })
            .map(|this| {
                if let Some(view) = view {
                    this.child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .when(accepts_project_paths, |body| {
                                body.on_drop(project_drop_listener::<DraggedSelection>(&view))
                                    .on_drop(project_drop_listener::<DraggedTab>(&view))
                                    .on_drop(project_drop_listener::<ProjectEntryId>(&view))
                            })
                            .when(accepts_external_paths, |body| {
                                let view = view.clone();
                                body.on_drop(move |paths: &ExternalPaths, window, cx| {
                                    view.update(cx, |view, cx| {
                                        view.add_paths_to_terminal(paths.paths(), window, cx);
                                    });
                                })
                            })
                            .child(view),
                    )
                } else {
                    this.child(
                        div().p_4().child(
                            Label::localized(if !self.pending_terminal_spawns.is_empty() {
                                "Starting terminal…"
                            } else if self.supports_terminal(cx) {
                                "Create a terminal to get started"
                            } else {
                                "Open a project that supports terminals"
                            })
                            .color(Color::Muted),
                        ),
                    )
                }
            })
    }
}

fn project_drop_listener<T: 'static>(
    view: &Entity<TerminalView>,
) -> impl Fn(&T, &mut Window, &mut App) + 'static {
    let view = view.clone();
    move |dropped, window, cx| {
        view.update(cx, |view, cx| view.paste_project_drop(dropped, window, cx));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use super::{TerminalId, TerminalView, WorkspaceTerminalPanel};
    use gpui::{App, Entity, FutureExt as _, TestAppContext, UpdateGlobal as _};
    use settings::{DirenvSettings, SettingsStore, Shell};
    use std::time::Duration;
    use util::shell::ShellKind;

    const READY_LINE: &str = "qmr-test-shell-ready";

    pub fn configure_interactive_shell(cx: &mut App) {
        let (program, args) = if cfg!(windows) {
            let program = util::shell::get_windows_system_shell();
            let args = if ShellKind::new(&program, true) == ShellKind::Cmd {
                vec!["/d", "/q", "/k", "echo", READY_LINE]
            } else {
                vec![
                    "-NoLogo",
                    "-NoProfile",
                    "-NoExit",
                    "-Command",
                    "Write-Output",
                    READY_LINE,
                ]
            };
            (program, args)
        } else {
            (
                "/bin/sh".to_owned(),
                vec!["-c", "echo \"$1\"; exec /bin/sh -i", "sh", READY_LINE],
            )
        };
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.project.load_direnv = Some(DirenvSettings::Disabled);
                settings.terminal.get_or_insert_default().project.shell =
                    Some(Shell::WithArguments {
                        program,
                        args: args.into_iter().map(str::to_owned).collect(),
                        title_override: None,
                    });
            })
        });
    }

    pub async fn wait_for_ready_shell(
        panel: &Entity<WorkspaceTerminalPanel>,
        cx: &mut TestAppContext,
    ) -> (TerminalId, Entity<TerminalView>) {
        cx.condition(panel, |panel, _| panel.visible_terminal_view().is_some())
            .await;
        let (id, view) = panel.read_with(cx, |panel, _| {
            (
                panel.active_terminal_id().unwrap(),
                panel.visible_terminal_view().unwrap().clone(),
            )
        });
        // Windows can display 0xc0000142 if the owning window closes a ConPTY
        // before the child attaches. A view can already exist at that point.
        let terminal = view.read_with(cx, |view, _| view.terminal().clone());
        terminal
            .condition::<terminal::Event>(cx, |terminal, _| {
                !terminal.has_active_pty_resources()
                    || terminal
                        .get_content()
                        .lines()
                        .any(|line| line.trim() == READY_LINE)
            })
            .with_timeout(Duration::from_secs(15), &cx.executor())
            .await
            .expect("test shell did not print its startup message");
        assert!(
            terminal.read_with(cx, |terminal, _| terminal.has_active_pty_resources()),
            "test shell exited during startup"
        );
        (id, view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, UpdateGlobal as _};
    use settings::SettingsStore;
    use std::cell::Cell;
    use util::{path, paths::PathStyle};

    fn init_test(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let settings = SettingsStore::test(cx);
            cx.set_global(settings);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            search::init(cx);
            init(cx);
        });
    }

    fn add_terminal(
        panel: &Entity<WorkspaceTerminalPanel>,
        window: &mut Window,
        cx: &mut App,
    ) -> TerminalId {
        panel.update(cx, |panel, cx| {
            let terminal_id = TerminalId::new();
            let terminal = cx.new(|cx| {
                terminal::TerminalBuilder::new_display_only(
                    terminal::terminal_settings::CursorShape::default(),
                    terminal::terminal_settings::AlternateScroll::On,
                    None,
                    0,
                    cx.background_executor(),
                    PathStyle::local(),
                )
                .subscribe(cx)
            });
            let view = cx.new(|cx| {
                TerminalView::new(
                    terminal,
                    panel.workspace.clone(),
                    panel.project.downgrade(),
                    window,
                    cx,
                )
            });
            panel.insert_terminal(
                terminal_id,
                WorkspaceTerminalKind::Shell { force_local: false },
                view,
                None,
                None,
                Some("Shell".into()),
                None,
                true,
                true,
                window,
                cx,
            );
            terminal_id
        })
    }

    #[gpui::test]
    async fn vim_command_keeps_output_without_restoring_it(cx: &mut TestAppContext) {
        use futures::StreamExt as _;
        use util::shell::ShellKind;

        cx.executor().allow_parking();
        init_test(cx);
        cx.update(|cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.terminal.get_or_insert_default().project.shell =
                        Some(settings::Shell::Program(
                            if cfg!(windows) {
                                "cmd.exe"
                            } else {
                                "/unused-terminal-shell"
                            }
                            .into(),
                        ));
                });
            });
        });
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let fs = fs::FakeFs::new(cx.executor());
        fs.insert_tree(root, serde_json::json!({})).await;
        let project = Project::test(fs, [root], cx).await;
        let (workspace, cx) =
            cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
        let (panel, shell_id, workspace_id, editor) =
            workspace.update_in(cx, |workspace, window, cx| {
                workspace.set_random_database_id();
                let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
                workspace.add_panel(panel.clone(), window, cx);
                let shell_id = add_terminal(&panel, window, cx);
                let editor = cx.new(|cx| Editor::single_line(window, cx));
                workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
                (panel, shell_id, workspace.database_id().unwrap(), editor)
            });
        cx.run_until_parked();
        for code in [0, 7] {
            let command = match ShellKind::system() {
                ShellKind::PowerShell | ShellKind::Pwsh => format!(
                    "Write-Output (Get-Location).Path; Write-Output 'retained-output'; exit {code}"
                ),
                ShellKind::Cmd => format!("cd & echo retained-output& exit /b {code}"),
                _ => format!("pwd; echo retained-output; exit {code}"),
            };
            workspace.update_in(cx, |workspace, window, cx| {
                editor.focus_handle(cx).focus(window, cx);
                WorkspaceTerminalPanel::run_shell_command(workspace, command, window, cx);
            });
            cx.condition(&panel, |panel, _| {
                panel.active_terminal_id().is_some_and(|id| id != shell_id)
            })
            .await;
            let (id, terminal) = panel.read_with(cx, |panel, cx| {
                (
                    panel.active_terminal_id().unwrap(),
                    panel
                        .visible_terminal_view()
                        .unwrap()
                        .read(cx)
                        .terminal()
                        .clone(),
                )
            });
            let mut events = cx.events::<TerminalEvent, _>(&terminal);
            let timeout = cx.executor().timer(Duration::from_secs(10)).fuse();
            futures::pin_mut!(timeout);
            loop {
                let content = terminal.read_with(cx, |terminal, _| terminal.get_content());
                if content.contains("retained-output") {
                    assert!(content.contains("terminal_view"), "{content}");
                    break;
                }
                futures::select! {
                    event = events.next().fuse() => assert!(event.is_some()),
                    _ = timeout => panic!("command output timed out: {content}"),
                }
            }
            cx.condition(&terminal, |terminal, _| {
                !terminal.has_active_pty_resources()
            })
            .await;
            cx.run_until_parked();
            cx.update(|window, cx| {
                assert!(editor.focus_handle(cx).is_focused(window));
                assert!(panel.read(cx).has_terminal(id));
                assert!(
                    TerminalMetadataStore::global(cx)
                        .read(cx)
                        .entry(id)
                        .is_none()
                );
                let saved = KeyValueStore::global(cx)
                    .scoped(PANEL_KEY)
                    .read(&i64::from(workspace_id).to_string())
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    serde_json::from_str::<SerializedPanel>(&saved)
                        .unwrap()
                        .last_active_terminal_id,
                    Some(shell_id.to_key_string())
                );
                panel.update(cx, |panel, cx| panel.close_terminal(id, window, cx));
                assert_eq!(panel.read(cx).active_terminal_id(), Some(shell_id));
            });
        }
    }

    #[gpui::test]
    async fn restoring_an_empty_cwd_uses_the_project_directory(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        init_test(cx);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let fs = fs::FakeFs::new(cx.executor());
        fs.insert_tree(root, serde_json::json!({})).await;
        let project = Project::test(fs, [root], cx).await;
        let (workspace, cx) =
            cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
        let id = TerminalId::new();
        let panel = workspace.update_in(cx, |workspace, window, cx| {
            let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
            workspace.add_panel(panel.clone(), window, cx);
            let metadata = TerminalMetadata {
                terminal_id: id,
                title: "Terminal".into(),
                custom_title: Some("saved shell".into()),
                created_at: Utc::now(),
                worktree_paths: workspace.project().read(cx).worktree_paths(cx),
                remote_connection: None,
                working_directory: Some(PathBuf::new()),
                force_local: false,
                workspace_id: workspace.database_id(),
            };
            panel.update(cx, |panel, cx| {
                assert_eq!(
                    panel
                        .terminal_restore_working_directory(&metadata, Some(workspace), cx)
                        .as_deref(),
                    Some(root)
                );
                panel.restore_terminal(metadata, false, Some(workspace), window, cx);
            });
            panel
        });
        cx.condition(&panel, |panel, _| panel.has_terminal(id))
            .await;
        let terminal = panel.read_with(cx, |panel, cx| {
            assert_eq!(
                panel
                    .terminal_metadata(id, cx)
                    .unwrap()
                    .custom_title
                    .as_deref(),
                Some("saved shell")
            );
            panel
                .visible_terminal_view()
                .unwrap()
                .read(cx)
                .terminal()
                .clone()
        });
        terminal.update(cx, |terminal, _| {
            terminal.write_init_command(b"exit\r".as_slice())
        });
        cx.condition(&panel, |panel, _| !panel.has_terminal(id))
            .await;
    }

    #[gpui::test]
    async fn shell_command_rejects_collaboration_guests(cx: &mut TestAppContext) {
        init_test(cx);
        let project = Project::test(fs::FakeFs::new(cx.executor()), [], cx).await;
        project.update(cx, |project, _| project.mark_as_collab_for_testing());
        let (workspace, cx) =
            cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
        workspace.update_in(cx, |workspace, window, cx| {
            let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
            workspace.add_panel(panel.clone(), window, cx);
            WorkspaceTerminalPanel::run_shell_command(workspace, "echo test".into(), window, cx);
            assert!(panel.read(cx).pending_terminal_spawns.is_empty());
            assert!(workspace.expanded_dock_position(cx).is_none());
        });
    }

    #[gpui::test]
    fn shortcuts_target_the_focused_terminal(cx: &App) {
        for asset in ["keymaps/default-windows.json", "keymaps/default-linux.json"] {
            let bindings =
                settings::KeymapFile::load_asset_allow_partial_failure(asset, cx).unwrap();
            let keymap = gpui::Keymap::new(bindings);
            for (parent, close_action, search_action) in [
                (
                    "WorkspaceTerminal",
                    "workspace_terminal::CloseTerminal",
                    "workspace_terminal::ToggleSearch",
                ),
                ("Pane", "pane::CloseActiveItem", "buffer_search::Deploy"),
            ] {
                let contexts = ["Workspace", parent, "Terminal"]
                    .map(|context| gpui::KeyContext::parse(context).unwrap());
                let word_shortcut = [gpui::Keystroke::parse("ctrl-w").unwrap()];
                let (word_matches, _) = keymap.bindings_for_input(&word_shortcut, &contexts);
                assert!(
                    word_matches.first().is_some_and(|binding| binding
                        .action()
                        .partial_eq(&crate::SendKeystroke("ctrl-w".into()))),
                    "{asset} in {parent} should forward Ctrl+W to the shell"
                );
                for (key, action) in [
                    ("ctrl-f4", close_action),
                    ("ctrl-shift-w", close_action),
                    ("ctrl-shift-f", search_action),
                ]
                .into_iter()
                .chain(
                    asset
                        .ends_with("default-linux.json")
                        .then_some(("find", search_action)),
                ) {
                    let shortcut = [gpui::Keystroke::parse(key).unwrap()];
                    let (matches, _) = keymap.bindings_for_input(&shortcut, &contexts);
                    assert_eq!(
                        matches.first().map(|binding| binding.action().name()),
                        Some(action),
                        "{asset} in {parent}: {key}",
                    );
                }
            }
        }
    }

    #[gpui::test]
    async fn external_file_drop_pastes_paths_into_the_active_terminal(cx: &mut TestAppContext) {
        use gpui::{FileDropEvent, VisualTestContext};

        init_test(cx);
        let fs = fs::FakeFs::new(cx.executor());
        let project = Project::test(fs, [], cx).await;
        let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let (view, inactive_terminal) = window
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace();
                let panel = workspace.update(cx, |workspace, cx| {
                    let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
                    workspace.add_panel(panel.clone(), window, cx);
                    panel
                });
                let inactive_id = add_terminal(&panel, window, cx);
                add_terminal(&panel, window, cx);
                workspace.update(cx, |workspace, cx| {
                    workspace.focus_panel::<WorkspaceTerminalPanel>(window, cx);
                });
                let panel = panel.read(cx);
                (
                    panel.visible_terminal_view().unwrap().clone(),
                    panel.terminals[&inactive_id]
                        .view
                        .read(cx)
                        .terminal()
                        .clone(),
                )
            })
            .unwrap();
        cx.run_until_parked();

        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let position = view.read_with(&cx, |view, cx| view.terminal_bounds(cx).bounds.center());
        let paths = [path!("/first file.txt"), path!("/second.txt")];
        cx.simulate_event(FileDropEvent::Entered {
            position,
            paths: ExternalPaths(
                paths
                    .into_iter()
                    .map(PathBuf::from)
                    .chain([PathBuf::from("line\nbreak.txt")])
                    .collect(),
            ),
        });
        cx.simulate_event(FileDropEvent::Submit { position });

        cx.update(|window, cx| {
            assert!(view.focus_handle(cx).is_focused(window));
            let terminal = view.read(cx).terminal().clone();
            let expected = format!(
                " {} {} ",
                shlex::try_quote(paths[0]).unwrap(),
                shlex::try_quote(paths[1]).unwrap(),
            );
            assert_eq!(
                terminal.update(cx, |terminal, _| terminal.take_input_log()),
                [expected.into_bytes()],
            );
            assert!(
                inactive_terminal.update(cx, |terminal, _| terminal.take_input_log().is_empty())
            );
        });
    }

    #[gpui::test]
    async fn internal_file_drops_paste_paths_into_the_active_terminal(cx: &mut TestAppContext) {
        use gpui::MouseButton;
        use util::rel_path::rel_path;
        use workspace::{DraggedSelection, SelectedEntry};

        struct ProjectSelectionSource([SelectedEntry; 2]);
        impl Render for ProjectSelectionSource {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("selection-source")
                    .debug_selector(|| "selection-source".into())
                    .size(px(40.))
                    .on_drag(
                        DraggedSelection {
                            active_selection: self.0[0],
                            marked_selections: Arc::from(self.0),
                        },
                        |_, _, _, cx| cx.new(|_| gpui::Empty),
                    )
            }
        }

        init_test(cx);
        let fs = fs::FakeFs::new(cx.executor());
        let root = std::path::Path::new(path!("/project"));
        let names = ["first file.txt", "second.txt"];
        fs.insert_tree(
            root,
            serde_json::json!({ "first file.txt": "", "second.txt": "" }),
        )
        .await;
        let project = Project::test(fs, [root], cx).await;
        let entries = project.read_with(cx, |project, cx| {
            let worktree = project.visible_worktrees(cx).next().unwrap().read(cx);
            names.map(|name| SelectedEntry {
                worktree_id: worktree.id(),
                entry_id: worktree.entry_for_path(rel_path(name)).unwrap().id,
            })
        });
        let (workspace, cx) =
            cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
        workspace
            .update_in(cx, |workspace, window, cx| {
                workspace.open_abs_path(root.join(names[0]), Default::default(), window, cx)
            })
            .await
            .unwrap();
        let view = workspace.update_in(cx, |workspace, window, cx| {
            let source = cx.new(|_| ProjectSelectionSource(entries));
            workspace.set_titlebar_item(source.into(), window, cx);
            let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
            workspace.add_panel(panel.clone(), window, cx);
            add_terminal(&panel, window, cx);
            workspace.focus_panel::<WorkspaceTerminalPanel>(window, cx);
            panel.read(cx).visible_terminal_view().unwrap().clone()
        });
        cx.run_until_parked();
        let paths = names.map(|name| {
            shlex::try_quote(root.join(name).to_str().unwrap())
                .unwrap()
                .into_owned()
        });
        for (source, expected) in [
            ("selection-source", format!(" {} {} ", paths[0], paths[1])),
            ("TAB-0", format!(" {} ", paths[0])),
        ] {
            let source = cx.debug_bounds(source).unwrap().center();
            let destination =
                view.read_with(cx, |view, cx| view.terminal_bounds(cx).bounds.center());
            cx.simulate_mouse_down(source, MouseButton::Left, Default::default());
            cx.simulate_mouse_move(
                source + gpui::point(px(8.), px(0.)),
                MouseButton::Left,
                Default::default(),
            );
            cx.simulate_mouse_move(destination, MouseButton::Left, Default::default());
            cx.simulate_mouse_up(destination, MouseButton::Left, Default::default());
            cx.update(|window, cx| {
                assert!(view.focus_handle(cx).is_focused(window));
                let terminal = view.read(cx).terminal().clone();
                assert_eq!(
                    terminal.update(cx, |terminal, _| terminal.take_input_log()),
                    [expected.into_bytes()],
                );
            });
        }
    }

    #[gpui::test]
    async fn hiding_terminal_panel_preserves_session(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs::FakeFs::new(cx.executor());
        fs.insert_tree(path!("/project"), serde_json::json!({"main.rs":""}))
            .await;
        let project = Project::test(fs, [path!("/project").as_ref()], cx).await;
        let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let (workspace, panel, terminal_id, terminal_view) = window
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                let panel = workspace.update(cx, |workspace, cx| {
                    let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
                    workspace.add_panel(panel.clone(), window, cx);
                    panel
                });
                let terminal_id = add_terminal(&panel, window, cx);
                let terminal_view = panel.read(cx).visible_terminal_view().unwrap().clone();
                panel.update(cx, |_, cx| cx.emit(PanelEvent::Activate));
                (workspace, panel, terminal_id, terminal_view)
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |_, _, cx| {
                assert_eq!(
                    workspace.read(cx).expanded_dock_position(cx),
                    Some(DockPosition::Left)
                );
                panel.update(cx, |_, cx| cx.emit(PanelEvent::Close));
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |_, _, cx| {
                assert_eq!(workspace.read(cx).expanded_dock_position(cx), None);
                assert_eq!(panel.read(cx).active_terminal_id(), Some(terminal_id));
                assert_eq!(panel.read(cx).visible_terminal_view(), Some(&terminal_view));
                assert!(
                    TerminalMetadataStore::global(cx)
                        .read(cx)
                        .entry(terminal_id)
                        .is_some()
                );
                panel.update(cx, |_, cx| cx.emit(PanelEvent::Activate));
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |_, _, cx| {
                assert_eq!(
                    workspace.read(cx).expanded_dock_position(cx),
                    Some(DockPosition::Left)
                );
                assert_eq!(panel.read(cx).visible_terminal_view(), Some(&terminal_view));
            })
            .unwrap();
    }

    #[gpui::test]
    async fn project_path_changes_reindex_unopened_terminals(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs::FakeFs::new(cx.executor());
        fs.insert_tree(path!("/project"), serde_json::json!({"main.rs":""}))
            .await;
        fs.insert_tree(path!("/extra"), serde_json::json!({"other.rs":""}))
            .await;
        let project = Project::test(fs, [path!("/project").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace =
            multi_workspace.read_with(cx, |multi_workspace, _| multi_workspace.workspace().clone());
        let panel = workspace.update_in(cx, |workspace, window, cx| {
            let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
            workspace.add_panel(panel.clone(), window, cx);
            panel
        });
        cx.run_until_parked();
        let live_id = cx.update(|window, cx| add_terminal(&panel, window, cx));
        let (saved, remote) = cx.update(|_, cx| {
            let store = TerminalMetadataStore::global(cx);
            let initial = store.read(cx).entry(live_id).unwrap().clone();
            let saved: Vec<_> = ["Build", "Server"]
                .into_iter()
                .map(|title| TerminalMetadata {
                    force_local: false,
                    terminal_id: TerminalId::new(),
                    custom_title: Some(title.into()),
                    working_directory: Some(path!("/project/subdirectory").into()),
                    ..initial.clone()
                })
                .collect();
            let remote = TerminalMetadata {
                force_local: false,
                terminal_id: TerminalId::new(),
                remote_connection: Some(remote::RemoteConnectionOptions::Ssh(
                    remote::SshConnectionOptions {
                        host: "another-host".into(),
                        ..Default::default()
                    },
                )),
                ..initial
            };
            store.update(cx, |store, cx| {
                for metadata in saved.iter().chain(std::iter::once(&remote)) {
                    store.save(metadata.clone(), cx);
                }
            });
            (saved, remote)
        });
        let mut old_paths = project.read_with(cx, |project, cx| project.worktree_paths(cx));
        let (added, _) = project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(path!("/extra"), true, cx)
            })
            .await
            .unwrap();
        let added_id = added.read_with(cx, |worktree, _| worktree.id());

        for remove in [false, true] {
            if remove {
                project.update(cx, |project, cx| project.remove_worktree(added_id, cx));
            }
            cx.run_until_parked();
            let new_paths = project.read_with(cx, |project, cx| project.worktree_paths(cx));
            assert_ne!(old_paths, new_paths);
            cx.update(|_, cx| {
                let store = TerminalMetadataStore::global(cx);
                let store = store.read(cx);
                assert_eq!(panel.read(cx).terminals.len(), 1);
                assert!(
                    store
                        .entries_for_path(old_paths.folder_path_list(), None)
                        .next()
                        .is_none()
                );
                assert!(
                    store
                        .entries_for_main_worktree_path(old_paths.main_worktree_path_list(), None)
                        .next()
                        .is_none()
                );
                for terminal_id in std::iter::once(live_id)
                    .chain(saved.iter().map(|metadata| metadata.terminal_id))
                {
                    assert!(
                        store
                            .entries_for_path(new_paths.folder_path_list(), None)
                            .any(|metadata| metadata.terminal_id == terminal_id)
                    );
                    assert!(
                        store
                            .entries_for_main_worktree_path(
                                new_paths.main_worktree_path_list(),
                                None
                            )
                            .any(|metadata| metadata.terminal_id == terminal_id)
                    );
                }
                for metadata in &saved {
                    let expected = TerminalMetadata {
                        worktree_paths: new_paths.clone(),
                        ..metadata.clone()
                    };
                    assert_eq!(store.entry(metadata.terminal_id), Some(&expected));
                }
                assert_eq!(store.entry(remote.terminal_id), Some(&remote));
            });
            old_paths = new_paths;
        }

        let expected = cx.update(|_, cx| {
            let store = TerminalMetadataStore::global(cx);
            store.read(cx).entries().cloned().collect::<Vec<_>>()
        });
        cx.run_until_parked();
        cx.update(|_, cx| TerminalMetadataStore::init_global(cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let store = TerminalMetadataStore::global(cx);
            for metadata in &expected {
                assert_eq!(store.read(cx).entry(metadata.terminal_id), Some(metadata));
            }
        });
    }

    #[gpui::test]
    async fn focusing_terminal_acknowledges_bells_without_popups(cx: &mut TestAppContext) {
        assert_focusing_terminal_acknowledges_bells(TerminalNotificationDisplay::Never, cx).await;
    }

    #[gpui::test]
    async fn focusing_terminal_acknowledges_bells_and_dismisses_popups(cx: &mut TestAppContext) {
        assert_focusing_terminal_acknowledges_bells(TerminalNotificationDisplay::PrimaryScreen, cx)
            .await;
    }

    async fn assert_focusing_terminal_acknowledges_bells(
        notification_display: TerminalNotificationDisplay,
        cx: &mut TestAppContext,
    ) {
        init_test(cx);
        cx.update(|cx| {
            release_channel::init_test(
                semver::Version::new(0, 1, 0),
                release_channel::ReleaseChannel::Stable,
                cx,
            );
            let mut settings = WorkspaceTerminalSettings::get_global(cx).clone();
            settings.notify_on_bell = notification_display;
            settings.play_sound_on_bell = settings::TerminalNotificationSound::Never;
            WorkspaceTerminalSettings::override_global(settings, cx);
        });
        let fs = fs::FakeFs::new(cx.executor());
        let project = Project::test(fs, [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace =
            multi_workspace.read_with(cx, |multi_workspace, _| multi_workspace.workspace().clone());
        let panel = workspace.update_in(cx, |workspace, window, cx| {
            let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
            workspace.add_panel(panel.clone(), window, cx);
            panel
        });
        let terminal_id = cx.update(|window, cx| add_terminal(&panel, window, cx));
        let terminal_view = panel.read_with(cx, |panel, _| {
            panel.visible_terminal_view().unwrap().clone()
        });
        let terminal = terminal_view.read_with(cx, |view, _| view.terminal().clone());
        let focused = Rc::new(Cell::new(0));
        let _subscription = cx.update(|_, cx| {
            let focused = focused.clone();
            cx.subscribe(&panel, move |_, event, _| {
                if matches!(event, WorkspaceTerminalEvent::ActiveViewFocused) {
                    focused.set(focused.get() + 1);
                }
            })
        });
        cx.update(|window, cx| {
            window.activate_window();
            workspace.update(cx, |workspace, cx| {
                workspace.focus_panel::<WorkspaceTerminalPanel>(window, cx);
            });
        });
        cx.run_until_parked();

        for _ in 0..2 {
            panel.update(cx, |_, cx| cx.emit(PanelEvent::Close));
            cx.run_until_parked();
            cx.update(|window, cx| workspace.focus_handle(cx).focus(window, cx));
            cx.run_until_parked();
            terminal.update(cx, |_, cx| cx.emit(TerminalEvent::Bell));
            cx.run_until_parked();
            let popups = panel.read_with(cx, |panel, _| {
                let terminal = panel.terminals.get(&terminal_id).unwrap();
                assert!(terminal.has_notification);
                assert_eq!(
                    terminal.notification_windows.len(),
                    usize::from(notification_display == TerminalNotificationDisplay::PrimaryScreen)
                );
                terminal.notification_windows.clone()
            });
            let focus_count = focused.get();
            cx.dispatch_action(ToggleFocus);
            cx.run_until_parked();
            cx.update(|window, cx| {
                let panel = panel.read(cx);
                assert_eq!(panel.visible_terminal_view(), Some(&terminal_view));
                assert!(terminal_view.focus_handle(cx).is_focused(window));
                let terminal = panel.terminals.get(&terminal_id).unwrap();
                assert!(!terminal.has_notification);
                assert!(terminal.notification_windows.is_empty());
                for popup in popups {
                    assert!(popup.entity(cx).is_err());
                }
            });
            assert!(focused.get() > focus_count);
        }
    }

    #[gpui::test]
    async fn terminal_rename_and_close_preserve_other_sessions(cx: &mut TestAppContext) {
        init_test(cx);
        cx.update(|cx| {
            let asset = if cfg!(windows) {
                "keymaps/default-windows.json"
            } else {
                "keymaps/default-linux.json"
            };
            cx.bind_keys(
                settings::KeymapFile::load_asset_allow_partial_failure(asset, cx).unwrap(),
            );
        });
        let fs = fs::FakeFs::new(cx.executor());
        fs.insert_tree(path!("/project"), serde_json::json!({"main.rs":""}))
            .await;
        let project = Project::test(fs, [path!("/project").as_ref()], cx).await;
        let buffer = project
            .update(cx, |project, cx| project.create_buffer(None, false, cx))
            .await
            .unwrap();
        let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let (panel, first, second) = window
            .update(cx, |multi_workspace, window, cx| {
                let panel = multi_workspace.workspace().update(cx, |workspace, cx| {
                    let editor = cx.new(|cx| Editor::for_buffer(buffer, None, window, cx));
                    workspace.add_item_to_active_pane(Box::new(editor), None, true, window, cx);
                    let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
                    workspace.add_panel(panel.clone(), window, cx);
                    panel
                });
                let first = add_terminal(&panel, window, cx);
                let second = add_terminal(&panel, window, cx);
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    workspace.focus_panel::<WorkspaceTerminalPanel>(window, cx);
                });
                panel.update(cx, |panel, cx| {
                    assert!(panel.rename_terminal(first, "Build".into(), cx))
                });
                (panel, first, second)
            })
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            let store = TerminalMetadataStore::global(cx);
            assert_eq!(
                store.read(cx).entry(first).unwrap().custom_title.as_deref(),
                Some("Build")
            );
        });
        let terminal = panel.read_with(cx, |panel, cx| {
            panel
                .visible_terminal_view()
                .unwrap()
                .read(cx)
                .terminal()
                .clone()
        });
        cx.simulate_keystrokes(window.into(), "ctrl-w");
        assert_eq!(
            terminal.update(cx, |terminal, _| terminal.take_input_log()),
            vec![vec![0x17]]
        );
        assert_eq!(
            panel.read_with(cx, |panel, _| panel.active_terminal_id()),
            Some(second)
        );
        cx.simulate_keystrokes(window.into(), "ctrl-f4");
        window
            .update(cx, |multi_workspace, window, cx| {
                let active_pane = multi_workspace.workspace().read(cx).active_pane();
                assert_eq!(active_pane.read(cx).items_len(), 1);
                let panel = panel.read(cx);
                assert_eq!(panel.active_terminal_id(), Some(first));
                assert!(panel.has_terminal(first));
                assert!(!panel.has_terminal(second));
                let view = panel.visible_terminal_view().unwrap();
                assert!(view.focus_handle(cx).contains_focused(window, cx));
            })
            .unwrap();
        cx.simulate_keystrokes(window.into(), "ctrl-shift-w");
        cx.run_until_parked();
        panel.read_with(cx, |panel, cx| {
            assert_eq!(panel.active_terminal_id(), None);
            assert!(panel.terminals(cx).is_empty());
        });
        cx.update(|cx| {
            assert!(
                TerminalMetadataStore::global(cx)
                    .read(cx)
                    .entries()
                    .next()
                    .is_none()
            )
        });
    }

    #[gpui::test]
    async fn switching_workspaces_retains_terminal_entities(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs::FakeFs::new(cx.executor());
        fs.insert_tree(path!("/first"), serde_json::json!({"main.rs":""}))
            .await;
        fs.insert_tree(path!("/second"), serde_json::json!({"main.rs":""}))
            .await;
        let first_project = Project::test(fs.clone(), [path!("/first").as_ref()], cx).await;
        let second_project = Project::test(fs, [path!("/second").as_ref()], cx).await;
        let window =
            cx.add_window(|window, cx| MultiWorkspace::test_new(first_project, window, cx));
        window
            .update(cx, |multi_workspace, window, cx| {
                let first_workspace = multi_workspace.workspace().clone();
                let panel = first_workspace.update(cx, |workspace, cx| {
                    let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
                    workspace.add_panel(panel.clone(), window, cx);
                    panel
                });
                let terminal_id = add_terminal(&panel, window, cx);
                let view = panel.read(cx).visible_terminal_view().unwrap().clone();
                multi_workspace.test_add_workspace(second_project, window, cx);
                multi_workspace.activate(first_workspace, None, window, cx);
                assert_eq!(panel.read(cx).active_terminal_id(), Some(terminal_id));
                assert_eq!(panel.read(cx).visible_terminal_view(), Some(&view));
                assert_eq!(panel.read(cx).terminals(cx).len(), 1);
            })
            .unwrap();
    }

    #[test]
    fn legacy_panel_state_ignores_agent_session_fields() {
        let terminal_id = TerminalId::new();
        let serialized = serde_json::json!({
            "selected_agent": {"unknown_old_agent":{}},
            "last_active_thread":{"session_id":"old"},
            "last_active_terminal_id": terminal_id.to_key_string(),
        });
        let state: SerializedPanel = serde_json::from_value(serialized).unwrap();
        assert_eq!(
            state.last_active_terminal_id,
            Some(terminal_id.to_key_string())
        );
    }

    #[gpui::test]
    async fn concurrent_panel_loads_share_one_panel(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs::FakeFs::new(cx.executor());
        let project = Project::test(fs, [], cx).await;
        let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let (first, second) = window
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().downgrade();
                (
                    WorkspaceTerminalPanel::load(workspace.clone(), window.to_async(cx)),
                    WorkspaceTerminalPanel::load(workspace, window.to_async(cx)),
                )
            })
            .unwrap();
        let (first, second) = futures::join!(first, second);
        assert_eq!(first.unwrap(), second.unwrap());
    }

    struct ShellStartupModal(FocusHandle);

    impl EventEmitter<gpui::DismissEvent> for ShellStartupModal {}
    impl workspace::ModalView for ShellStartupModal {}

    impl Focusable for ShellStartupModal {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.0.clone()
        }
    }

    impl Render for ShellStartupModal {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().track_focus(&self.0)
        }
    }

    async fn shell_startup_window(cx: &mut TestAppContext) -> WindowHandle<MultiWorkspace> {
        cx.executor().allow_parking();
        init_test(cx);
        cx.update(test_support::configure_interactive_shell);
        let fs = fs::FakeFs::new(cx.executor());
        let project = Project::test(fs, [], cx).await;
        cx.add_window(|window, cx| MultiWorkspace::test_new(project, window, cx))
    }

    fn add_shell_startup_panel(
        window: WindowHandle<MultiWorkspace>,
        cx: &mut TestAppContext,
    ) -> Entity<WorkspaceTerminalPanel> {
        window
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
                    workspace.add_panel(panel.clone(), window, cx);
                    panel
                })
            })
            .unwrap()
    }

    #[gpui::test]
    async fn shell_startup_preserves_modal_focus(cx: &mut TestAppContext) {
        assert_shell_startup_preserves_modal_focus(false, cx).await;
    }

    #[gpui::test]
    async fn shell_startup_preserves_existing_modal_focus(cx: &mut TestAppContext) {
        assert_shell_startup_preserves_modal_focus(true, cx).await;
    }

    async fn assert_shell_startup_preserves_modal_focus(
        modal_first: bool,
        cx: &mut TestAppContext,
    ) {
        let window = shell_startup_window(cx).await;
        let panel = add_shell_startup_panel(window, cx);
        let (modal_focus, kept_focus_at_launch) = window
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    let modal_focus = cx.focus_handle();
                    let open_modal =
                        |workspace: &mut Workspace, window: &mut Window, cx: &mut App| {
                            workspace.toggle_modal(window, cx, |_, _| {
                                ShellStartupModal(modal_focus.clone())
                            });
                            modal_focus.focus(window, cx);
                        };
                    if modal_first {
                        open_modal(workspace, window, cx);
                    }
                    WorkspaceTerminalPanel::open_shell(workspace, None, false, window, cx);
                    assert_eq!(panel.read(cx).pending_terminal_spawns.len(), 1);
                    let kept_focus_at_launch = !modal_first || modal_focus.is_focused(window);
                    if !modal_first {
                        open_modal(workspace, window, cx);
                    }
                    (modal_focus, kept_focus_at_launch)
                })
            })
            .unwrap();

        test_support::wait_for_ready_shell(&panel, cx).await;
        window
            .update(cx, |multi_workspace, window, cx| {
                assert!(kept_focus_at_launch);
                assert!(
                    multi_workspace
                        .active_modal::<ShellStartupModal>(cx)
                        .is_some()
                );
                assert!(modal_focus.is_focused(window));
            })
            .unwrap();
    }

    #[gpui::test]
    async fn shell_startup_preserves_another_workspaces_focus(cx: &mut TestAppContext) {
        let window = shell_startup_window(cx).await;
        let panel = add_shell_startup_panel(window, cx);
        let fs = fs::FakeFs::new(cx.executor());
        let project = Project::test(fs, [], cx).await;
        let buffer = project
            .update(cx, |project, cx| project.create_buffer(None, false, cx))
            .await
            .unwrap();
        let (other_workspace, other_focus) = window
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    WorkspaceTerminalPanel::open_shell(workspace, None, false, window, cx);
                });
                assert_eq!(panel.read(cx).pending_terminal_spawns.len(), 1);
                let other_workspace = multi_workspace.test_add_workspace(project, window, cx);
                let editor = cx.new(|cx| Editor::for_buffer(buffer, None, window, cx));
                let other_focus = editor.focus_handle(cx);
                other_workspace.update(cx, |workspace, cx| {
                    workspace.add_item_to_active_pane(Box::new(editor), None, true, window, cx);
                });
                other_focus.focus(window, cx);
                (other_workspace, other_focus)
            })
            .unwrap();

        let (_, view) = test_support::wait_for_ready_shell(&panel, cx).await;
        window
            .update(cx, |multi_workspace, window, cx| {
                assert_eq!(multi_workspace.workspace(), &other_workspace);
                assert!(!view.focus_handle(cx).is_focused(window));
                assert!(other_focus.is_focused(window));
            })
            .unwrap();
    }

    #[gpui::test]
    async fn shell_startup_preserves_other_panel_focus_during_panel_load(cx: &mut TestAppContext) {
        use workspace::dock::test::TestPanel;

        let window = shell_startup_window(cx).await;
        let workspace = window
            .read_with(cx, |multi_workspace, _| multi_workspace.workspace().clone())
            .unwrap();
        let sibling_focus = window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    let pane_focus = workspace.active_pane().focus_handle(cx);
                    pane_focus.focus(window, cx);
                    let sibling = cx.new(|cx| TestPanel::new(DockPosition::Left, 100, cx));
                    let sibling_focus = sibling.focus_handle(cx);
                    workspace.add_panel(sibling, window, cx);
                    assert!(workspace.panel::<WorkspaceTerminalPanel>(cx).is_none());
                    WorkspaceTerminalPanel::open_shell(workspace, None, false, window, cx);
                    workspace.focus_panel::<TestPanel>(window, cx);
                    sibling_focus
                })
            })
            .unwrap();

        workspace
            .condition::<workspace::Event>(cx, |workspace, cx| {
                workspace.panel::<WorkspaceTerminalPanel>(cx).is_some()
            })
            .await;
        let panel = workspace.read_with(cx, |workspace, cx| {
            workspace.panel::<WorkspaceTerminalPanel>(cx).unwrap()
        });
        test_support::wait_for_ready_shell(&panel, cx).await;
        window
            .update(cx, |_, window, cx| {
                assert!(sibling_focus.is_focused(window));
                assert!(!WorkspaceTerminalPanel::is_visible(&workspace, cx));
            })
            .unwrap();
    }

    #[gpui::test]
    async fn shell_startup_transfers_focus_from_the_panel_to_the_shell(cx: &mut TestAppContext) {
        let window = shell_startup_window(cx).await;
        let panel = add_shell_startup_panel(window, cx);
        window
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    WorkspaceTerminalPanel::open_shell(workspace, None, false, window, cx);
                });
            })
            .unwrap();

        let (_, view) = test_support::wait_for_ready_shell(&panel, cx).await;
        window
            .update(cx, |_, window, cx| {
                assert!(view.focus_handle(cx).is_focused(window))
            })
            .unwrap();
    }

    #[gpui::test]
    async fn terminal_search_and_background_shell_exit(cx: &mut TestAppContext) {
        init_test(cx);
        cx.update(|cx| {
            cx.bind_keys(
                settings::KeymapFile::load_asset_allow_partial_failure(
                    "keymaps/default-windows.json",
                    cx,
                )
                .unwrap(),
            );
        });
        let fs = fs::FakeFs::new(cx.executor());
        let project = Project::test(fs, [], cx).await;
        let buffer = project
            .update(cx, |project, cx| project.create_buffer(None, false, cx))
            .await
            .unwrap();
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace =
            multi_workspace.read_with(cx, |multi_workspace, _| multi_workspace.workspace().clone());
        let (panel, editor, editor_search, first, second) =
            workspace.update_in(cx, |workspace, window, cx| {
                let editor = cx.new(|cx| Editor::for_buffer(buffer, None, window, cx));
                let editor_search = cx.new(|cx| BufferSearchBar::new(None, window, cx));
                let toolbar = workspace.active_pane().read(cx).toolbar().clone();
                toolbar.update(cx, |toolbar, cx| {
                    toolbar.add_item(editor_search.clone(), window, cx);
                });
                workspace.add_item_to_active_pane(Box::new(editor.clone()), None, true, window, cx);
                let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
                workspace.add_panel(panel.clone(), window, cx);
                let first = add_terminal(&panel, window, cx);
                let second = add_terminal(&panel, window, cx);
                workspace.focus_panel::<WorkspaceTerminalPanel>(window, cx);
                (panel, editor, editor_search, first, second)
            });
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-shift-f");
        cx.run_until_parked();
        let terminal = panel.read_with(cx, |panel, cx| {
            let terminal = panel.terminals.get(&second).unwrap();
            let search = terminal.search_bar.as_ref().unwrap();
            assert!(!search.read(cx).is_dismissed());
            assert!(editor_search.read(cx).is_dismissed());
            terminal.view.read(cx).terminal().clone()
        });
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.close_panel::<WorkspaceTerminalPanel>(window, cx);
            editor.focus_handle(cx).focus(window, cx);
        });
        cx.run_until_parked();
        terminal.update(cx, |_, cx| cx.emit(TerminalEvent::CloseTerminal));
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(editor.focus_handle(cx).contains_focused(window, cx));
            assert_eq!(panel.read(cx).active_terminal_id(), Some(first));
            assert!(!panel.read(cx).has_terminal(second));
            assert!(
                TerminalMetadataStore::global(cx)
                    .read(cx)
                    .entry(second)
                    .is_none()
            );
        });
    }
}
