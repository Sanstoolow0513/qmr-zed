use crate::{Dock, dock::PanelTool};
use gpui::{Action, Anchor, AnyView, App, Context, Entity, Render, Subscription, Window};
use settings::SettingsStore;
use std::sync::Arc;
use ui::{ContextMenu, PopoverMenu, PopoverMenuHandle, Tooltip, prelude::*};
use util::ResultExt;

struct ProjectAction {
    label: SharedString,
    action: Box<dyn Action>,
    enabled: Arc<dyn Fn(&App) -> bool>,
}

struct ProjectStatus {
    view: AnyView,
    visible: Box<dyn Fn(&mut App) -> bool>,
}

pub struct WorkspaceTools {
    docks: [Entity<Dock>; 3],
    project_actions: Vec<ProjectAction>,
    status_items: Vec<ProjectStatus>,
    menu: PopoverMenuHandle<ContextMenu>,
    _subscriptions: Vec<Subscription>,
}

impl WorkspaceTools {
    pub fn new(docks: [Entity<Dock>; 3], cx: &mut Context<Self>) -> Self {
        let mut subscriptions: Vec<_> = docks
            .iter()
            .map(|dock| cx.observe(dock, |_, _, cx| cx.notify()))
            .collect();
        subscriptions.push(cx.observe_global::<SettingsStore>(|_, cx| cx.notify()));
        Self {
            docks,
            project_actions: Vec::new(),
            status_items: Vec::new(),
            menu: Default::default(),
            _subscriptions: subscriptions,
        }
    }

    pub fn add_project_action(
        &mut self,
        label: impl Into<SharedString>,
        action: Box<dyn Action>,
        enabled: Arc<dyn Fn(&App) -> bool>,
        cx: &mut Context<Self>,
    ) {
        self.project_actions.push(ProjectAction {
            label: label.into(),
            action,
            enabled,
        });
        cx.notify();
    }

    pub fn add_status_item(
        &mut self,
        view: AnyView,
        visible: impl Fn(&mut App) -> bool + 'static,
        cx: &mut Context<Self>,
    ) {
        self.status_items.push(ProjectStatus {
            view,
            visible: Box::new(visible),
        });
        cx.notify();
    }

    pub fn show_menu(&self, window: &mut Window, cx: &mut App) {
        self.menu.show(window, cx);
    }

    fn panel_tools(&self, window: &Window, cx: &App) -> Vec<PanelTool> {
        self.docks
            .iter()
            .flat_map(|dock| PanelTool::collect(dock, window, cx))
            .collect()
    }

    fn build_menu(
        &self,
        visible_keys: &[&str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ContextMenu> {
        let tools = self.panel_tools(window, cx);
        let actions: Vec<_> = self
            .project_actions
            .iter()
            .filter(|entry| (entry.enabled)(cx))
            .map(|entry| (entry.label.clone(), entry.action.boxed_clone()))
            .collect();
        let statuses: Vec<_> = self
            .status_items
            .iter()
            .filter(|item| (item.visible)(cx))
            .map(|item| item.view.clone())
            .collect();
        ContextMenu::build(window, cx, |mut menu, _, cx| {
            for tool in tools
                .into_iter()
                .filter(|tool| !visible_keys.contains(&tool.key))
            {
                let row_tool = tool.clone();
                menu = menu.custom_entry(
                    move |window, cx| row_tool.render_menu_row(window, cx),
                    move |window, cx| tool.activate(window, cx),
                );
            }
            for (label, action) in actions {
                menu = menu.action(label, action).localize_last();
            }
            if !statuses.is_empty() {
                menu = menu.separator().header(i18n::text("Project Status", cx));
                for view in statuses {
                    menu = menu.custom_row(move |_, _| {
                        div().w_full().child(view.clone()).into_any_element()
                    });
                }
            }
            menu
        })
    }
}

impl Render for WorkspaceTools {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tools = self.panel_tools(window, cx);
        let keys = primary_keys(&tools.iter().map(|tool| tool.key).collect::<Vec<_>>());
        let children = keys
            .iter()
            .filter_map(|key| tools.iter().find(|tool| tool.key == *key))
            .map(|tool| tool.render(true, window, cx))
            .collect::<Vec<_>>();
        let weak = cx.weak_entity();
        let menu = PopoverMenu::new("workspace-tools-menu")
            .with_handle(self.menu.clone())
            .anchor(Anchor::TopRight)
            .menu(move |window, cx| {
                weak.update(cx, |this, cx| this.build_menu(&keys, window, cx))
                    .log_err()
            })
            .trigger_with_tooltip(
                IconButton::new("workspace-tools-toggle", IconName::Ellipsis)
                    .icon_size(IconSize::Medium)
                    .size(ButtonSize::Medium)
                    .width(rems_from_px(28_f32))
                    .tab_index(0isize)
                    .aria_label(i18n::text("More", cx)),
                Tooltip::localized_text("More"),
            );
        h_flex()
            .id("workspace-tools")
            .debug_selector(|| "workspace-tools".into())
            .role(gpui::Role::Toolbar)
            .aria_label(i18n::text("Tools", cx))
            .tab_group()
            .relative()
            .gap_1()
            .flex_none()
            .children(children)
            .child(menu)
    }
}

fn primary_keys(available_keys: &[&'static str]) -> Vec<&'static str> {
    ["ProjectPanel", "GitPanel", "workspace_terminal"]
        .into_iter()
        .filter(|key| available_keys.contains(key))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_tools_follow_availability_and_keep_their_order() {
        assert_eq!(
            primary_keys(&[
                "OutlinePanel",
                "workspace_terminal",
                "project-search",
                "GitPanel",
                "project-diagnostics",
                "ProjectPanel"
            ]),
            ["ProjectPanel", "GitPanel", "workspace_terminal"]
        );
        assert_eq!(
            primary_keys(&["workspace_terminal", "OutlinePanel"]),
            ["workspace_terminal"]
        );
    }
}
