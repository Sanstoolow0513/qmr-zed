use super::*;
use gpui::TestAppContext;
use util::path;

#[gpui::test]
async fn opening_a_project_keeps_ungrouped_shells_in_the_same_window(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let app = cx.update(workspace::AppState::test);
    cx.update(|cx| {
        project::DisableAiSettings::register(cx);
        editor::init(cx);
        terminal_view::workspace_terminal_panel::init(cx);
    });
    let folder = std::path::PathBuf::from(path!("/project"));
    app.fs
        .as_fake()
        .insert_tree(&folder, serde_json::json!({}))
        .await;
    let project = project::Project::test(app.fs.clone(), [], cx).await;
    let (multi, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    let scratch = multi.read_with(cx, |multi, _| multi.workspace().clone());
    let panel = scratch.update_in(cx, |workspace, window, cx| {
        let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
        workspace.add_panel(panel.clone(), window, cx);
        panel.update(cx, |panel, cx| {
            panel.new_terminal(Some(workspace), window, cx)
        });
        panel
    });
    cx.condition(&panel, |panel, _| panel.active_terminal_id().is_some())
        .await;
    let (id, view) = panel.read_with(cx, |panel, _| {
        (
            panel.active_terminal_id().unwrap(),
            panel.visible_terminal_view().unwrap().clone(),
        )
    });
    let sidebar = cx.new_window_entity(|window, cx| Sidebar::new(multi.clone(), window, cx));
    multi.update(cx, |multi, cx| multi.register_sidebar(sidebar.clone(), cx));
    let named = multi
        .update_in(cx, |multi, window, cx| {
            multi.open_project(vec![folder.clone()], OpenMode::Activate, window, cx)
        })
        .await
        .unwrap();
    cx.run_until_parked();
    multi.read_with(cx, |multi, _| {
        assert_eq!(multi.workspace(), &named);
        assert!(multi.workspaces().any(|workspace| workspace == &scratch));
    });
    sidebar.update_in(cx, |sidebar, window, cx| {
        let index = sidebar
            .entries
            .iter()
            .position(|entry| {
                matches!(
                    entry, Entry::Project { title, .. } if title == "Ungrouped"
                )
            })
            .unwrap();
        assert!(
            matches!(&sidebar.entries[index + 1], Entry::Terminal(terminal)
            if terminal.metadata.terminal_id == id && terminal.workspace.as_ref() == Some(&scratch))
        );
        sidebar.activate_entry(index + 1, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        multi.read_with(cx, |multi, _| multi.workspace().clone()),
        scratch
    );
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.visible_terminal_view(), Some(&view));
        assert!(view.read(cx).terminal().read(cx).has_active_pty_resources());
    });
    scratch.update_in(cx, |workspace, window, cx| {
        workspace.add_folder_to_project(&workspace::AddFolderToProject, window, cx)
    });
    cx.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![folder]));
    cx.run_until_parked();
    multi.read_with(cx, |multi, cx| {
        assert_eq!(multi.workspace(), &named);
        assert!(scratch.read(cx).root_paths(cx).is_empty());
        assert_eq!(panel.read(cx).visible_terminal_view(), Some(&view));
    });
}

#[gpui::test]
async fn folderless_terminals_follow_their_owner_across_project_switches(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        terminal_view::workspace_terminal_panel::init(cx);
    });
    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree(path!("/project"), serde_json::json!({}))
        .await;
    let first_project = project::Project::test(fs.clone(), [], cx).await;
    let second_project = project::Project::test(fs.clone(), [], cx).await;
    let other_project = project::Project::test(fs.clone(), [], cx).await;
    let named_project = project::Project::test(fs, [path!("/project").as_ref()], cx).await;
    let other_window =
        cx.add_window(|window, cx| MultiWorkspace::test_new(other_project, window, cx));
    let other_id = other_window
        .update(cx, |mw, _, cx| {
            mw.set_random_database_id(cx);
            mw.workspace().read(cx).database_id().unwrap()
        })
        .unwrap();
    let (multi, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(first_project, window, cx));
    let (first, second) = multi.update_in(cx, |multi, window, cx| {
        multi.set_random_database_id(cx);
        let first = multi.workspace().clone();
        let second = multi.test_add_workspace(second_project, window, cx);
        (first, second)
    });
    let panel = second.update_in(cx, |workspace, window, cx| {
        assert!(workspace.database_id().is_none());
        let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
        workspace.add_panel(panel.clone(), window, cx);
        WorkspaceTerminalPanel::run_shell_command(workspace, "echo scratch".into(), window, cx);
        panel
    });
    cx.condition(&panel, |panel, _| panel.active_terminal_id().is_some())
        .await;
    let (second_id, original_view) = panel.read_with(cx, |panel, _| {
        (
            panel.active_terminal_id().unwrap(),
            panel.visible_terminal_view().unwrap().clone(),
        )
    });
    multi.update_in(cx, |multi, window, cx| {
        multi.test_add_workspace(named_project, window, cx);
    });
    let sidebar = cx.new_window_entity(|window, cx| Sidebar::new(multi.clone(), window, cx));
    multi.update(cx, |multi, cx| {
        multi.register_sidebar(sidebar.clone(), cx);
        multi.open_sidebar(cx);
    });
    cx.run_until_parked();
    let first_id = TerminalId::from_key_string("8e8ab7c0-09df-47db-bbc9-666d38165931").unwrap();
    let foreign_id = TerminalId::from_key_string("8e8ab7c0-09df-47db-bbc9-666d38165933").unwrap();
    cx.update(|_, cx| {
        let owners = [
            (first_id, first.read(cx).database_id().unwrap()),
            (foreign_id, other_id),
        ];
        TerminalMetadataStore::global(cx).update(cx, |store, cx| {
            for (terminal_id, owner) in owners {
                store.save(
                    TerminalMetadata {
                        terminal_id,
                        workspace_id: Some(owner),
                        force_local: false,
                        title: "Scratch".into(),
                        custom_title: None,
                        created_at: chrono::Utc::now(),
                        worktree_paths: Default::default(),
                        remote_connection: None,
                        working_directory: None,
                    },
                    cx,
                );
            }
        });
    });
    cx.run_until_parked();
    sidebar.update_in(cx, |sidebar, window, cx| {
        let owners: HashMap<_, _> = sidebar
            .entries
            .iter()
            .filter_map(|entry| {
                let Entry::Terminal(terminal) = entry else {
                    return None;
                };
                Some((
                    terminal.metadata.terminal_id,
                    terminal.workspace.clone().unwrap(),
                ))
            })
            .collect();
        assert_eq!(
            owners,
            HashMap::from([(first_id, first.clone()), (second_id, second.clone())])
        );
        sidebar.set_group_expanded(&first.read(cx).project_group_key(cx), false, cx);
        sidebar
            .filter_editor
            .update(cx, |editor, cx| editor.set_text("unmatched", window, cx));
        sidebar.update_entries(cx);
        assert!(sidebar.entries.is_empty());
        sidebar.toggle_terminal_switcher(false, window, cx);
        let switcher = sidebar.switcher.as_ref().unwrap();
        assert_eq!(
            switcher
                .read(cx)
                .entries()
                .iter()
                .map(|entry| entry.terminal_id)
                .collect::<HashSet<_>>(),
            HashSet::from([first_id, second_id])
        );
        switcher.update(cx, |_, cx| {
            cx.emit(TerminalSwitcherEvent::Confirmed(second_id))
        });
    });
    assert_eq!(
        multi.read_with(cx, |multi, _| multi.workspace().clone()),
        second
    );
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.visible_terminal_view(), Some(&original_view))
    });
    let terminal = original_view.read_with(cx, |view, _| view.terminal().clone());
    cx.condition(&terminal, |terminal, _| {
        !terminal.has_active_pty_resources()
    })
    .await;
    assert!(terminal.read_with(cx, |terminal, _| terminal.get_content().contains("scratch")));
}

#[gpui::test]
async fn saved_terminals_remain_visible_after_project_path_changes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        terminal_view::workspace_terminal_panel::init(cx);
    });
    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree(path!("/project"), serde_json::json!({"main.rs":""}))
        .await;
    fs.insert_tree(path!("/extra"), serde_json::json!({"other.rs":""}))
        .await;
    let project = project::Project::test(fs, [path!("/project").as_ref()], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace =
        multi_workspace.read_with(cx, |multi_workspace, _| multi_workspace.workspace().clone());
    workspace.update_in(cx, |workspace, window, cx| {
        let panel = cx.new(|cx| WorkspaceTerminalPanel::new(workspace, window, cx));
        workspace.add_panel(panel, window, cx);
    });
    let sidebar =
        cx.new_window_entity(|window, cx| Sidebar::new(multi_workspace.clone(), window, cx));
    multi_workspace.update(cx, |workspace, cx| {
        workspace.register_sidebar(sidebar.clone(), cx);
        workspace.open_sidebar(cx);
    });
    cx.run_until_parked();
    sidebar.read_with(cx, |sidebar, _| {
        assert!(
            sidebar
                .entries
                .iter()
                .any(|entry| matches!(entry, Entry::Project { branch: None, .. }))
        );
    });
    let terminal_ids: HashSet<_> = cx.update(|_, cx| {
        let paths = project.read(cx).worktree_paths(cx);
        TerminalMetadataStore::global(cx).update(cx, |store, cx| {
            [
                ("8e8ab7c0-09df-47db-bbc9-666d38165931", "Build"),
                ("8e8ab7c0-09df-47db-bbc9-666d38165932", "Server"),
            ]
            .into_iter()
            .map(|(terminal_id, title)| {
                let terminal_id = TerminalId::from_key_string(terminal_id).unwrap();
                store.save(
                    TerminalMetadata {
                        force_local: false,
                        workspace_id: None,
                        terminal_id,
                        title: title.into(),
                        custom_title: None,
                        created_at: chrono::Utc::now(),
                        worktree_paths: paths.clone(),
                        remote_connection: None,
                        working_directory: None,
                    },
                    cx,
                );
                terminal_id
            })
            .collect()
        })
    });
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
        multi_workspace.update(cx, |workspace, _| workspace.test_expand_all_groups());
        sidebar.update_in(cx, |sidebar, window, cx| {
            sidebar.update_entries(cx);
            let visible_ids: HashSet<_> = sidebar
                .entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Terminal(terminal) => Some(terminal.metadata.terminal_id),
                    Entry::Project { .. } => None,
                })
                .collect();
            assert_eq!(visible_ids, terminal_ids);
            sidebar.toggle_terminal_switcher(false, window, cx);
            let switcher = sidebar.switcher.as_ref().unwrap();
            let switcher_ids: HashSet<_> = switcher
                .read(cx)
                .entries()
                .iter()
                .map(|metadata| metadata.terminal_id)
                .collect();
            assert_eq!(switcher_ids, terminal_ids);
            switcher.update(cx, |_, cx| cx.emit(TerminalSwitcherEvent::Dismissed));
        });
        cx.run_until_parked();
    }
}

#[gpui::test]
async fn terminal_entries_filter_collapse_and_close(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        terminal_view::workspace_terminal_panel::init(cx);
    });
    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree(path!("/project"), serde_json::json!({"main.rs":""}))
        .await;
    let project = project::Project::test(fs, [path!("/project").as_ref()], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    multi_workspace.update(cx, |workspace, cx| workspace.retain_active_workspace(cx));
    multi_workspace.update(cx, |workspace, _| workspace.test_expand_all_groups());
    let sidebar =
        cx.new_window_entity(|window, cx| Sidebar::new(multi_workspace.clone(), window, cx));
    multi_workspace.update(cx, |workspace, cx| {
        workspace.register_sidebar(sidebar.clone(), cx);
        workspace.open_sidebar(cx);
    });
    cx.run_until_parked();
    let terminal_id = TerminalId::from_key_string("8e8ab7c0-09df-47db-bbc9-666d38165931").unwrap();
    cx.update(|_, cx| {
        let metadata = TerminalMetadata {
            force_local: false,
            workspace_id: None,
            terminal_id,
            title: "Shell".into(),
            custom_title: Some("Build".into()),
            created_at: chrono::Utc::now(),
            worktree_paths: project.read(cx).worktree_paths(cx),
            remote_connection: None,
            working_directory: None,
        };
        TerminalMetadataStore::global(cx).update(cx, |store, cx| store.save(metadata, cx));
    });
    cx.run_until_parked();
    sidebar.update_in(cx, |sidebar, window, cx| {
        sidebar.update_entries(cx);
        assert_eq!(sidebar.entries.len(), 2);
        let key = sidebar.entries[0].key().clone();
        sidebar.set_group_expanded(&key, false, cx);
        sidebar.update_entries(cx);
        assert_eq!(sidebar.entries.len(), 1);
        sidebar
            .filter_editor
            .update(cx, |editor, cx| editor.set_text("build", window, cx));
        sidebar.update_entries(cx);
        assert_eq!(
            sidebar.entries.len(),
            2,
            "search reveals terminals in collapsed projects"
        );
        sidebar.selection = Some(1);
        sidebar.close_selected_terminal(window, cx);
        assert!(
            TerminalMetadataStore::global(cx)
                .read(cx)
                .entry(terminal_id)
                .is_none()
        );
        sidebar.reset_filter_editor_text(window, cx);
        sidebar.update_entries(cx);
        assert_eq!(
            sidebar.entries.len(),
            1,
            "closing a terminal preserves its project"
        );
    });

    sidebar.update_in(cx, |sidebar, window, cx| {
        sidebar.filter_editor.update(cx, |editor, cx| {
            editor.set_text("no matching projects or terminals", window, cx)
        });
        sidebar.update_entries(cx);
        assert!(sidebar.entries.is_empty());
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let header = cx
        .debug_bounds("workspace-sidebar-header")
        .expect("the header remains visible when filtering returns no entries");
    let add_project = cx
        .debug_bounds("ICON-FolderAdd")
        .expect("add project remains reachable without visible entries");
    assert!(header.contains(&add_project.center()));
    let clear_filter = cx
        .debug_bounds("ICON-Close")
        .expect("an unmatched search can still be cleared");
    assert!(header.contains(&clear_filter.center()));
    cx.simulate_click(clear_filter.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    sidebar.read_with(cx, |sidebar, cx| {
        assert!(!sidebar.has_filter_query(cx));
        assert_eq!(sidebar.entries.len(), 1);
    });

    let close_sidebar = cx
        .debug_bounds("ICON-ThreadsSidebarLeftOpen")
        .expect("the sidebar toggle is available in the header");
    assert!(header.contains(&close_sidebar.center()));
    cx.simulate_click(close_sidebar.center(), gpui::Modifiers::none());
    multi_workspace.read_with(cx, |workspace, _| assert!(!workspace.sidebar_open()));

    cx.update(|_, cx| {
        let mut settings = WorkspaceSidebarSettings::get_global(cx).clone();
        settings.position = settings::SidebarDockPosition::Right;
        WorkspaceSidebarSettings::override_global(settings, cx);
    });
    sidebar.update_in(cx, |sidebar, window, cx| {
        sidebar.set_width(Some(px(200.)), cx);
        sidebar.filter_editor.update(cx, |editor, cx| {
            editor.set_text("no matching projects or terminals", window, cx)
        });
        sidebar.update_entries(cx);
    });
    multi_workspace.update(cx, |workspace, cx| workspace.open_sidebar(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let header = cx
        .debug_bounds("workspace-sidebar-header")
        .expect("the narrow right sidebar retains its search header");
    assert!(header.size.width <= px(200.));
    for selector in [
        "ICON-FolderAdd",
        "ICON-Close",
        "ICON-ThreadsSidebarRightOpen",
    ] {
        let button = cx.debug_bounds(selector).expect("header action is visible");
        assert!(header.contains(&button.center()));
    }
}

#[gpui::test]
async fn terminal_rows_reflow_after_resizing_and_renaming(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        terminal_view::workspace_terminal_panel::init(cx);
    });
    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree(path!("/project"), serde_json::json!({"main.rs": ""}))
        .await;
    let project = project::Project::test(fs, [path!("/project").as_ref()], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let sidebar =
        cx.new_window_entity(|window, cx| Sidebar::new(multi_workspace.clone(), window, cx));
    multi_workspace.update(cx, |workspace, cx| {
        workspace.register_sidebar(sidebar.clone(), cx);
        workspace.open_sidebar(cx);
    });
    sidebar.update(cx, |sidebar, cx| sidebar.set_width(Some(px(200.)), cx));
    let terminal_id = TerminalId::from_key_string("8e8ab7c0-09df-47db-bbc9-666d38165931").unwrap();
    cx.update(|_, cx| {
        let metadata = TerminalMetadata {
            terminal_id,
            force_local: false,
            workspace_id: None,
            title: "Shell".into(),
            custom_title: None,
            created_at: chrono::Utc::now(),
            worktree_paths: project.read(cx).worktree_paths(cx),
            remote_connection: None,
            working_directory: None,
        };
        TerminalMetadataStore::global(cx).update(cx, |store, cx| store.save(metadata, cx));
    });

    let height = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        sidebar.read_with(cx, |sidebar, _| {
            assert!(matches!(sidebar.entries[1], Entry::Terminal(_)));
            sidebar.list_state.bounds_for_item(1).unwrap().size.height
        })
    };
    let rename = |title: SharedString, cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            TerminalMetadataStore::global(cx).update(cx, |store, cx| {
                store.rename_terminal(terminal_id, title, cx)
            });
        });
    };
    let one_line = height(cx);
    let icon_width = |cx: &mut gpui::VisualTestContext| {
        cx.debug_bounds("sidebar-terminal-icon-1")
            .unwrap()
            .size
            .width
    };
    let original_icon_width = icon_width(cx);
    let title = "Compile the server tests";
    rename(title.into(), cx);
    let two_lines = height(cx);
    assert!(two_lines > one_line);
    rename(format!("{} 验收Marker", title.repeat(12)).into(), cx);
    assert_eq!(
        height(cx),
        two_lines,
        "longer titles are limited to two lines"
    );
    let filter = |query: &'static str, cx: &mut gpui::VisualTestContext| {
        sidebar.update_in(cx, |sidebar, window, cx| {
            sidebar
                .filter_editor
                .update(cx, |editor, cx| editor.set_text(query, window, cx));
        });
        cx.run_until_parked();
    };
    filter("no matching terminal", cx);
    sidebar.read_with(cx, |sidebar, _| assert!(sidebar.entries.is_empty()));
    filter("验收marker", cx);
    assert_eq!(
        height(cx),
        two_lines,
        "the hidden suffix is still searchable"
    );
    filter("", cx);
    assert_eq!(height(cx), two_lines);

    rename(title.into(), cx);
    sidebar.update(cx, |sidebar, cx| sidebar.set_width(Some(px(600.)), cx));
    assert_eq!(height(cx), one_line);
    sidebar.update(cx, |sidebar, cx| sidebar.set_width(Some(px(200.)), cx));
    assert_eq!(height(cx), two_lines);
    cx.update(|_, cx| theme_settings::adjust_ui_font_size(cx, |size| size + px(6.)));
    assert!(height(cx) > two_lines);
    assert!(icon_width(cx) > original_icon_width);
    rename("Docs".into(), cx);
    let short_with_larger_font = height(cx);
    rename(title.into(), cx);
    assert!(height(cx) > short_with_larger_font);
    let row = sidebar.read_with(cx, |sidebar, _| {
        sidebar.list_state.bounds_for_item(1).unwrap()
    });
    cx.simulate_click(
        gpui::point(row.right() - px(15.), row.center().y),
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    sidebar.read_with(cx, |sidebar, cx| {
        assert!(
            TerminalMetadataStore::global(cx)
                .read(cx)
                .entry(terminal_id)
                .is_none()
        );
        assert!(matches!(
            sidebar.entries.as_slice(),
            [Entry::Project { .. }]
        ));
    });
}

#[gpui::test]
async fn project_row_tracks_external_branch_changes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = SettingsStore::test(cx);
        cx.set_global(settings);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        let themes = theme::ThemeRegistry::global(cx);
        theme_settings::load_user_theme(
            &themes,
            include_bytes!("../../../assets/themes/claude/claude.json"),
        )
        .unwrap();
        theme::GlobalTheme::update_theme(cx, themes.get("Claude Dark").unwrap());
        editor::init(cx);
        terminal_view::workspace_terminal_panel::init(cx);
    });
    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/project"),
        serde_json::json!({".git": {}, "main.rs": ""}),
    )
    .await;
    let dot_git = std::path::Path::new(path!("/project/.git"));
    fs.set_branch_name(dot_git, Some("main"));
    let project = project::Project::test(fs.clone(), [path!("/project").as_ref()], cx).await;
    let scan = project.read_with(cx, |project, cx| {
        project
            .visible_worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    });
    scan.await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    let sidebar =
        cx.new_window_entity(|window, cx| Sidebar::new(multi_workspace.clone(), window, cx));
    multi_workspace.update(cx, |ws, cx| {
        ws.register_sidebar(sidebar.clone(), cx);
        ws.open_sidebar(cx);
    });
    for name in ["main", "fix/calendar-load-performance-from-terminal"] {
        if name != "main" {
            fs.set_branch_name(dot_git, Some(name));
        }
        cx.condition(&sidebar, |sidebar, _| {
            sidebar.entries.iter().any(|entry| matches!(
            entry, Entry::Project { branch: Some((_, _, label)), .. } if label.as_ref() == name
        ))
        })
        .await;
    }
    for width in [200., 300., 420.] {
        sidebar.update(cx, |sidebar, cx| sidebar.set_width(Some(px(width)), cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let name = cx.debug_bounds("sidebar-project-name-0").unwrap();
        let branch = cx.debug_bounds("sidebar-project-branch-0").unwrap();
        let add_terminal = cx.debug_bounds("ICON-Plus").unwrap();
        assert!(name.size.width >= px(40.), "{width}: {name:?}");
        assert!(branch.size.width >= px(32.), "{width}: {branch:?}");
        assert!(
            name.right() <= branch.left(),
            "{width}: {name:?} {branch:?}"
        );
        assert!(
            branch.right() <= add_terminal.left(),
            "{width}: {branch:?} {add_terminal:?}"
        );
    }
    let row = sidebar.read_with(cx, |sidebar, _| {
        sidebar.list_state.bounds_for_item(0).unwrap()
    });
    cx.update(|window, cx| {
        let background = window
            .painted_quads()
            .iter()
            .find(|quad| quad.bounds == row.scale(window.scale_factor()))
            .and_then(|quad| quad.background.as_solid())
            .expect("the project header paints its own background at rest");
        let colors = cx.theme().colors();
        assert_ne!(background, colors.panel_background);
        assert_ne!(background, colors.toolbar_background);
    });
}
