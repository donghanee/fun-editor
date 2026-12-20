//! Choose a configured SSH host before editing the new profile.
use super::{Fulgur, tr};
use crate::fulgur::{sync::ssh::session::SshConfigHosts, ui::icons::CustomIcon};
use gpui_kit::component::{
    ActiveTheme, Icon, WindowExt,
    button::Button,
    command::{Command, CommandGroup, CommandItem, CommandState},
    h_flex, v_flex,
};
use gpui_kit::{
    AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Render,
    Styled, Task, Window, div, px,
};
use std::cell::Cell;

pub(super) struct ConfigHostPicker {
    command: Entity<CommandState>,
    hosts: Option<anyhow::Result<SshConfigHosts>>,
    owner: Entity<Fulgur>,
}

impl ConfigHostPicker {
    /// Show the searchable host list immediately, with manual entry available while it loads.
    pub(super) fn open(
        hosts: Task<anyhow::Result<SshConfigHosts>>,
        window: &mut Window,
        cx: &mut Context<Fulgur>,
    ) {
        let command = cx.new(|cx| CommandState::new(window, cx));
        let owner = cx.entity();
        let picker = cx.new(|cx| {
            cx.spawn(async move |picker, cx| {
                let hosts = hosts.await;
                picker.update(cx, |picker: &mut Self, cx| {
                    picker.hosts = Some(hosts);
                    cx.notify();
                })
            })
            .detach();
            Self {
                command: command.clone(),
                hosts: None,
                owner: owner.clone(),
            }
        });
        let focus_on_open = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if focus_on_open.replace(false) {
                let command = command.clone();
                window.defer(cx, move |window, cx| {
                    command.read(cx).focus_handle(cx).focus(window, cx);
                });
            }
            let owner = owner.clone();
            dialog
                .title(tr("Choose an SSH host", "SSH 호스트 선택"))
                .w(px(440.))
                .on_ok(|_, _, _| false)
                .child(picker.clone())
                .footer(
                    Button::new("manual-ssh-profile")
                        .debug_selector(|| "manual-ssh-profile".into())
                        .icon(CustomIcon::Plus)
                        .label(tr("Add manually", "수동 추가"))
                        .on_click(move |_, window, cx| {
                            owner.update(cx, |_, cx| Fulgur::show_profile_form(None, window, cx));
                        }),
                )
        });
    }
}

impl Render for ConfigHostPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hosts = self.hosts.as_ref().and_then(|result| result.as_ref().ok());
        let empty_text = match &self.hosts {
            None => tr("Reading ~/.ssh/config…", "~/.ssh/config 읽는 중…"),
            Some(Err(_)) => tr(
                "Could not read ~/.ssh/config.",
                "~/.ssh/config 파일을 읽을 수 없습니다.",
            ),
            Some(Ok(hosts)) if hosts.aliases.is_empty() => tr(
                "No hosts to select in ~/.ssh/config.",
                "~/.ssh/config에서 선택할 호스트가 없습니다.",
            ),
            Some(Ok(_)) => tr("No matching hosts.", "검색 결과가 없습니다."),
        };
        let mut group = CommandGroup::new().label("~/.ssh/config");
        if let Some(hosts) = hosts {
            group = group.items(
                hosts
                    .aliases
                    .iter()
                    .enumerate()
                    .map(|(index, alias)| host_item(index, alias)),
            );
        }
        let picker = cx.weak_entity();
        let list = Command::new(&self.command)
            .placeholder(tr("Search hosts…", "호스트 검색…"))
            .max_h(px(260.))
            .empty(move |_, _, _| div().px_3().py_4().text_sm().child(empty_text))
            .group(group)
            .on_confirm(move |index, window, cx| {
                let _ = picker.update(cx, |picker, cx| {
                    if let Some(Ok(hosts)) = &picker.hosts
                        && let Some(alias) = hosts.aliases.get(index.row)
                    {
                        picker.owner.update(cx, |_, cx| {
                            Fulgur::show_profile_form(Some(alias), window, cx);
                        });
                    }
                });
            });
        v_flex()
            .gap_2()
            .child(list)
            .children(hosts.and_then(config_warning).map(|warning| {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(warning)
            }))
    }
}

fn host_item(index: usize, alias: &str) -> CommandItem {
    let alias = gpui_kit::SharedString::from(alias.to_owned());
    CommandItem::new().label(alias.clone()).child(move |_, cx| {
        h_flex()
            .debug_selector(move || format!("ssh-host-row-{index}"))
            .w_full()
            .gap_2()
            .child(Icon::from(CustomIcon::Server).size_4())
            .child(div().flex_1().truncate().child(alias.clone()))
            .child(
                Icon::from(CustomIcon::ChevronRight)
                    .size_4()
                    .text_color(cx.theme().muted_foreground),
            )
    })
}

fn config_warning(hosts: &SshConfigHosts) -> Option<String> {
    if hosts.skipped.is_empty() {
        return None;
    }
    let settings: Vec<_> = hosts
        .skipped
        .iter()
        .map(|setting| match setting.as_str() {
            "Host patterns" => tr("Host patterns", "Host 패턴"),
            keyword => keyword,
        })
        .collect();
    Some(format!(
        "{} {}",
        tr(
            "Skipped unsupported settings:",
            "지원하지 않아 제외한 설정:"
        ),
        settings.join(", ")
    ))
}
