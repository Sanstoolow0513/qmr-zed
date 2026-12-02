use anyhow::{Context as _, Result};
use collections::HashMap;
use gpui::{App, AppContext as _, Context, Entity, Task, WeakEntity};

use futures::{FutureExt, future::Shared};
use language::LanguageName;
use remote::{Interactive, RemoteClient};
use rpc::proto;
use settings::{Settings, SettingsLocation};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use terminal::{
    Terminal, TerminalBuilder, TerminalMode, insert_zed_terminal_env,
    terminal_settings::TerminalSettings,
};
use util::{
    command::new_std_command,
    get_default_system_shell, get_system_shell, maybe,
    paths::PathStyle,
    rel_path::RelPath,
    shell::{Shell, ShellKind},
    shell_builder::ShellBuilder,
};

use crate::{Project, ProjectPath};

pub struct Terminals {
    pub(crate) local_handles: Vec<WeakEntity<terminal::Terminal>>,
}

impl Project {
    pub fn active_entry_directory(&self, cx: &App) -> Option<PathBuf> {
        let entry_id = self.active_entry()?;
        let worktree = self.worktree_for_entry(entry_id, cx)?;
        let worktree = worktree.read(cx);
        let entry = worktree.entry_for_id(entry_id)?;

        let absolute_path = worktree.absolutize(entry.path.as_ref());
        if entry.is_dir() {
            Some(absolute_path)
        } else {
            absolute_path.parent().map(|p| p.to_path_buf())
        }
    }

    pub fn active_project_directory(&self, cx: &App) -> Option<Arc<Path>> {
        self.active_entry()
            .and_then(|entry_id| self.worktree_for_entry(entry_id, cx))
            .into_iter()
            .chain(self.worktrees(cx))
            .find_map(|tree| tree.read(cx).root_dir())
    }

    pub fn first_project_directory(&self, cx: &App) -> Option<PathBuf> {
        let worktree = self.worktrees(cx).next()?;
        let worktree = worktree.read(cx);
        if worktree.root_entry()?.is_dir() {
            Some(worktree.abs_path().to_path_buf())
        } else {
            None
        }
    }

    pub fn create_terminal_shell(
        &mut self,
        cwd: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Task<Result<Entity<Terminal>>> {
        self.create_shell_at(cwd, false, cx)
    }

    /// Starts a shell in the requested directory on the project host or, when requested, locally.
    pub fn create_shell_at(
        &mut self,
        cwd: Option<PathBuf>,
        force_local: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<Entity<Terminal>>> {
        self.create_terminal(cwd, force_local, None, cx)
    }

    /// Runs one command in a PTY using the project host's shell.
    pub fn create_command_terminal(
        &mut self,
        command: String,
        cwd: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Task<Result<Entity<Terminal>>> {
        if !self.supports_terminal(cx) {
            return Task::ready(Err(anyhow::anyhow!(
                "This project does not support terminals"
            )));
        }
        let (program, args) = match self.host_shell_command(command, cx) {
            Ok(command) => command,
            Err(error) => return Task::ready(Err(error)),
        };
        self.create_terminal(
            cwd,
            false,
            Some(Shell::WithArguments {
                program,
                args,
                title_override: None,
            }),
            cx,
        )
    }

    fn create_terminal(
        &mut self,
        cwd: Option<PathBuf>,
        force_local: bool,
        command_shell: Option<Shell>,
        cx: &mut Context<Self>,
    ) -> Task<Result<Entity<Terminal>>> {
        let path = cwd.map(|p| Arc::from(&*p));
        let is_via_remote = !force_local && self.remote_client.is_some();
        let local_in_remote_project = force_local && self.remote_client.is_some();
        // A client directory can have the same spelling as an unrelated remote worktree.
        let project_path = path
            .as_ref()
            .filter(|_| !local_in_remote_project)
            .and_then(|path| self.find_worktree(path, cx))
            .map(|(worktree, path)| ProjectPath {
                worktree_id: worktree.read(cx).id(),
                path,
            });
        let settings_location = project_path.as_ref().map(|path| SettingsLocation {
            worktree_id: path.worktree_id,
            path: RelPath::empty(),
        });
        let settings = TerminalSettings::get(settings_location, cx).clone();
        // Activation scripts are typed into an interactive shell after it starts.
        let detect_venv = command_shell.is_none() && settings.detect_venv.as_option().is_some();
        let local_path = if is_via_remote { None } else { path.clone() };

        let toolchain = project_path
            .filter(|_| detect_venv)
            .map(|path| self.active_toolchain(path, LanguageName::new_static("Python"), cx));
        let remote_client = if force_local {
            None
        } else {
            self.remote_client.clone()
        };
        let remote_shell_request = remote_client
            .as_ref()
            .filter(|_| command_shell.is_none())
            .map(|remote_client| {
                remote_client
                    .read(cx)
                    .proto_client()
                    .request(proto::GetTerminalShell {
                        project_id: proto::REMOTE_SERVER_PROJECT_ID,
                        worktree_id: settings_location
                            .map(|settings_location| settings_location.worktree_id.to_proto()),
                    })
            });
        let shell = match &remote_client {
            Some(remote_client) => remote_client
                .read(cx)
                .shell()
                .unwrap_or_else(get_default_system_shell),
            None => settings.shell.program(),
        };
        let env_shell = match &remote_client {
            Some(_) => shell.clone(),
            None => get_system_shell(),
        };

        let path_style = if local_in_remote_project {
            PathStyle::local()
        } else {
            self.path_style(cx)
        };

        // Prepare a task for resolving the environment
        let env_task =
            self.resolve_directory_environment(&env_shell, path.clone(), remote_client.clone(), cx);

        let lang_registry = self.languages.clone();
        cx.spawn(async move |project, cx| {
            let shell_override = if let Some(remote_shell_request) = remote_shell_request {
                let response = remote_shell_request
                    .await
                    .context("failed to get terminal shell settings from remote server")?;
                let shell = response
                    .shell
                    .context("remote server returned no terminal shell")?;
                let shell = shell_from_proto(shell)
                    .context("remote server returned an invalid terminal shell")?;
                log::debug!("create_shell_at: using remote terminal shell setting: {shell:?}");
                Some(shell)
            } else {
                command_shell
            };
            let shell_program = shell_override.as_ref().map(Shell::program).unwrap_or(shell);
            let shell_kind = ShellKind::new(&shell_program, path_style.is_windows());
            let mut env = env_task.await.unwrap_or_default();
            env.extend(settings.env);

            let activation_script = maybe!(async {
                let toolchain = toolchain?.await?;
                let language = lang_registry
                    .language_for_name(&toolchain.language_name.0)
                    .await
                    .ok()?;
                let lister = language.toolchain_lister()?;
                Some(
                    cx.update(|cx| lister.activation_script(&toolchain, shell_kind, cx))
                        .await,
                )
            })
            .await
            .unwrap_or_default();

            let builder = project
                .update(cx, move |_, cx| {
                    let shell = shell_override.unwrap_or(settings.shell);
                    let (shell, env) = match remote_client {
                        Some(remote_client) => {
                            create_remote_shell(shell, env, path, remote_client, cx)?
                        }
                        None => (shell, env),
                    };
                    anyhow::Ok(TerminalBuilder::new(
                        local_path.map(|path| path.to_path_buf()),
                        TerminalMode::interactive(),
                        shell,
                        env,
                        settings.cursor_shape,
                        settings.alternate_scroll,
                        settings.max_scroll_history_lines,
                        settings.path_hyperlink_regexes,
                        Duration::from_millis(settings.path_hyperlink_timeout_ms),
                        is_via_remote,
                        cx.entity_id().as_u64(),
                        cx,
                        activation_script,
                        path_style,
                    ))
                })??
                .await?;
            project.update(cx, move |this, cx| {
                let terminal_handle = cx.new(|cx| builder.subscribe(cx));

                this.terminals
                    .local_handles
                    .push(terminal_handle.downgrade());

                let id = terminal_handle.entity_id();
                cx.observe_release(&terminal_handle, move |project, _terminal, cx| {
                    let handles = &mut project.terminals.local_handles;

                    if let Some(index) = handles
                        .iter()
                        .position(|terminal| terminal.entity_id() == id)
                    {
                        handles.remove(index);
                        cx.notify();
                    }
                })
                .detach();

                terminal_handle
            })
        })
    }

    pub fn terminal_settings<'a>(
        &'a self,
        path: &'a Option<PathBuf>,
        cx: &'a App,
    ) -> &'a TerminalSettings {
        let mut settings_location = None;
        if let Some(path) = path.as_ref()
            && let Some((worktree, _)) = self.find_worktree(path, cx)
        {
            settings_location = Some(SettingsLocation {
                worktree_id: worktree.read(cx).id(),
                path: RelPath::empty(),
            });
        }
        TerminalSettings::get(settings_location, cx)
    }

    pub fn exec_in_shell(
        &self,
        command: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<smol::process::Command>> {
        let path = self.first_project_directory(cx);
        let remote_client = self.remote_client.clone();
        let settings = self.terminal_settings(&path, cx).clone();
        let (command, args) = match self.host_shell_command(command, cx) {
            Ok(command) => command,
            Err(error) => return Task::ready(Err(error)),
        };

        let env_task = self.resolve_directory_environment(
            &command,
            path.as_ref().map(|p| Arc::from(&**p)),
            remote_client.clone(),
            cx,
        );

        cx.spawn(async move |project, cx| {
            let mut env = env_task.await.unwrap_or_default();
            env.extend(settings.env);

            project.update(cx, move |_, cx| {
                match remote_client {
                    Some(remote_client) => {
                        let command_template = remote_client.read(cx).build_command(
                            Some(command),
                            &args,
                            &env,
                            None,
                            None,
                            Interactive::No,
                        )?;
                        let mut command = new_std_command(command_template.program);
                        command.args(command_template.args);
                        command.envs(command_template.env);
                        Ok(command)
                    }
                    None => {
                        let mut command = new_std_command(command);
                        command.args(args);
                        command.envs(env);
                        if let Some(path) = path {
                            command.current_dir(path);
                        }
                        Ok(command)
                    }
                }
                .map(|mut process| {
                    util::set_pre_exec_to_start_new_session(&mut process);
                    smol::process::Command::from(process)
                })
            })?
        })
    }

    pub fn local_terminal_handles(&self) -> &Vec<WeakEntity<terminal::Terminal>> {
        &self.terminals.local_handles
    }

    fn host_shell_command(&self, command: String, cx: &App) -> Result<(String, Vec<String>)> {
        let shell = match &self.remote_client {
            Some(client) => Shell::Program(
                client
                    .read(cx)
                    .shell()
                    .context("the remote shell is unavailable")?,
            ),
            None => Shell::System,
        };
        Ok(ShellBuilder::new(&shell, self.path_style(cx).is_windows())
            .non_interactive()
            .build(Some(command), &[]))
    }

    fn resolve_directory_environment(
        &self,
        shell: &str,
        path: Option<Arc<Path>>,
        remote_client: Option<Entity<RemoteClient>>,
        cx: &mut App,
    ) -> Shared<Task<Option<HashMap<String, String>>>> {
        if let Some(path) = &path {
            let shell = Shell::Program(shell.to_string());
            self.environment
                .update(cx, |project_env, cx| match &remote_client {
                    Some(remote_client) => project_env.remote_directory_environment(
                        &shell,
                        path.clone(),
                        remote_client.clone(),
                        cx,
                    ),
                    None => project_env.local_directory_environment(&shell, path.clone(), cx),
                })
        } else {
            Task::ready(None).shared()
        }
    }
}

fn create_remote_shell(
    shell: Shell,
    mut env: HashMap<String, String>,
    working_directory: Option<Arc<Path>>,
    remote_client: Entity<RemoteClient>,
    cx: &App,
) -> Result<(Shell, HashMap<String, String>)> {
    insert_zed_terminal_env(&mut env, &release_channel::AppVersion::global(cx));

    let (program, args) = match shell {
        Shell::System => (None, Vec::new()),
        Shell::Program(program) => (Some(program), Vec::new()),
        Shell::WithArguments { program, args, .. } => (Some(program), args),
    };

    let command = remote_client.read(cx).build_command(
        program,
        args.as_slice(),
        &env,
        working_directory.map(|path| path.display().to_string()),
        None,
        Interactive::Yes,
    )?;

    log::debug!("Connecting to a remote server: {:?}", command.program);
    let host = remote_client.read(cx).connection_options().display_name();

    Ok((
        Shell::WithArguments {
            program: command.program,
            args: command.args,
            title_override: Some(format!("{} — Terminal", host)),
        },
        command.env,
    ))
}

pub fn shell_from_proto(proto: proto::Shell) -> anyhow::Result<Shell> {
    let shell_type = proto.shell_type.context("invalid shell type")?;
    let shell = match shell_type {
        proto::shell::ShellType::System(_) => Shell::System,
        proto::shell::ShellType::Program(program) => Shell::Program(program),
        proto::shell::ShellType::WithArguments(program) => Shell::WithArguments {
            program: program.program,
            args: program.args,
            title_override: None,
        },
    };
    Ok(shell)
}

pub fn shell_to_proto(shell: Shell) -> proto::Shell {
    let shell_type = match shell {
        Shell::System => proto::shell::ShellType::System(proto::System {}),
        Shell::Program(program) => proto::shell::ShellType::Program(program),
        Shell::WithArguments {
            program,
            args,
            title_override: _,
        } => proto::shell::ShellType::WithArguments(proto::shell::WithArguments { program, args }),
    };
    proto::Shell {
        shell_type: Some(shell_type),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, UpdateGlobal as _};
    use pretty_assertions::assert_eq;
    use settings::SettingsStore;

    async fn project_on_mock_host(
        cx: &mut TestAppContext,
        server: &mut TestAppContext,
    ) -> Entity<Project> {
        cx.update(|cx| {
            release_channel::init(semver::Version::new(0, 0, 0), cx);
            let settings = SettingsStore::test(cx);
            cx.set_global(settings);
        });
        server.update(|cx| release_channel::init(semver::Version::new(0, 0, 0), cx));
        let local = Project::test(fs::FakeFs::new(cx.executor()), [], cx).await;
        let (options, session, guard) = RemoteClient::fake_server(cx, server);
        let ping = server.new(|_| ());
        session.add_request_handler::<proto::Ping, _, _, _>(ping.downgrade(), |_, _, _| async {
            Ok(proto::Ack {})
        });
        drop(guard);
        let client = RemoteClient::connect_mock(options, cx).await;
        cx.update(|cx| {
            let local = local.read(cx);
            Project::remote(
                client,
                local.client(),
                node_runtime::NodeRuntime::unavailable(),
                local.user_store(),
                local.languages().clone(),
                local.fs().clone(),
                false,
                cx,
            )
        })
    }

    #[gpui::test]
    async fn command_terminal_uses_the_remote_host_shell(
        cx: &mut TestAppContext,
        server: &mut TestAppContext,
    ) {
        let project = project_on_mock_host(cx, server).await;
        project.read_with(cx, |project, cx| {
            let command = "printf '%s' 'two words' | cat";
            let (program, args) = project.host_shell_command(command.into(), cx).unwrap();
            let (shell, env) = create_remote_shell(
                Shell::WithArguments {
                    program,
                    args,
                    title_override: None,
                },
                HashMap::from_iter([("PROJECT_ENV".into(), "value".into())]),
                Some(Arc::from(Path::new("/remote/project"))),
                project.remote_client.clone().unwrap(),
                cx,
            )
            .unwrap();
            let (program, args) = shell.program_and_args();
            assert_eq!(program, "mock");
            assert_eq!(args, ["-t", "sh", "-c", command]);
            assert_eq!(env.get("PROJECT_ENV").map(String::as_str), Some("value"));
        });
    }

    #[gpui::test]
    async fn local_shell_in_a_remote_project_starts_in_the_client_directory(
        cx: &mut TestAppContext,
        server: &mut TestAppContext,
    ) {
        cx.executor().allow_parking();
        let project = project_on_mock_host(cx, server).await;
        let (program, args) = if cfg!(windows) {
            (
                "cmd.exe",
                vec![
                    "/d",
                    "/c",
                    r"if exist src\terminals.rs echo client-directory",
                ],
            )
        } else {
            (
                "/bin/sh",
                vec!["-c", "test -f src/terminals.rs && echo client-directory"],
            )
        };
        cx.update(|cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.terminal.get_or_insert_default().project.shell =
                        Some(settings::Shell::WithArguments {
                            program: program.into(),
                            args: args.into_iter().map(str::to_owned).collect(),
                            title_override: None,
                        });
                })
            })
        });
        let terminal = project
            .update(cx, |project, cx| {
                project.create_shell_at(Some(PathBuf::from(env!("CARGO_MANIFEST_DIR"))), true, cx)
            })
            .await
            .unwrap();
        cx.condition(&terminal, |terminal, _| {
            !terminal.has_active_pty_resources()
        })
        .await;
        assert!(terminal.read_with(cx, |terminal, _| {
            terminal.get_content().contains("client-directory")
        }));
    }

    async fn init_remote_client(
        cx: &mut TestAppContext,
        server_cx: &mut TestAppContext,
    ) -> Entity<RemoteClient> {
        cx.update(|cx| {
            release_channel::init(semver::Version::new(0, 0, 0), cx);
        });
        server_cx.update(|cx| {
            release_channel::init(semver::Version::new(0, 0, 0), cx);
        });

        let (opts, server_session, connect_guard) = RemoteClient::fake_server(cx, server_cx);
        let ping_handler = server_cx.new(|_| ());
        server_session.add_request_handler::<proto::Ping, _, _, _>(
            ping_handler.downgrade(),
            |_entity, _envelope, _cx| async { Ok(proto::Ack {}) },
        );
        drop(connect_guard);

        RemoteClient::connect_mock(opts, cx).await
    }

    #[gpui::test]
    async fn remote_exec_in_shell_uses_non_interactive_command(
        cx: &mut TestAppContext,
        server_cx: &mut TestAppContext,
    ) {
        let remote_client = init_remote_client(cx, server_cx).await;
        let project = cx.update(|cx| {
            let settings_store = settings::SettingsStore::test(cx);
            cx.set_global(settings_store);
            let client = client::Client::new(
                Arc::new(clock::FakeSystemClock::new()),
                http_client::FakeHttpClient::with_404_response(),
                cx,
            );
            let user_store = cx.new(|cx| client::UserStore::new(client.clone(), cx));
            Project::remote(
                remote_client,
                client,
                node_runtime::NodeRuntime::unavailable(),
                user_store,
                Arc::new(language::LanguageRegistry::test(
                    cx.background_executor().clone(),
                )),
                fs::FakeFs::new(cx.background_executor().clone()),
                false,
                cx,
            )
        });

        let exec_command = project
            .update(cx, |project, cx| {
                project.exec_in_shell("echo hello".to_string(), cx)
            })
            .await
            .unwrap();
        assert_eq!(exec_command.get_program(), "mock");
        assert_eq!(
            exec_command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec!["-T", "sh", "-c", "echo hello"],
        );
    }

    #[gpui::test]
    async fn remote_terminal_launch_uses_interactive_command(
        cx: &mut TestAppContext,
        server_cx: &mut TestAppContext,
    ) {
        let remote_client = init_remote_client(cx, server_cx).await;

        let (expected_title, (terminal_shell, _)) = cx.update(|cx| {
            let title = format!(
                "{} — Terminal",
                remote_client.read(cx).connection_options().display_name()
            );
            let shell = create_remote_shell(
                Shell::System,
                HashMap::default(),
                Some(Arc::from(Path::new("/work"))),
                remote_client,
                cx,
            )
            .unwrap();
            (title, shell)
        });
        assert_eq!(
            terminal_shell,
            Shell::WithArguments {
                program: "mock".to_string(),
                args: vec!["-t".to_string(), "sh".to_string()],
                title_override: Some(expected_title),
            },
        );
    }
}
