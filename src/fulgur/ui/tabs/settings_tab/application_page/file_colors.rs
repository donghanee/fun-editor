use crate::fulgur::{
    Fulgur,
    i18n::tr,
    settings::file_colors::{normalize_extension, resolve_color},
};
use gpui_kit::component::{
    ActiveTheme, Colorize, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    color_picker::{ColorPicker, ColorPickerState},
    dialog::DialogButtonProps,
    h_flex,
    input::{Input, InputState},
    notification::NotificationType,
    setting::{SettingGroup, SettingItem},
};
use gpui_kit::{
    App, AppContext, Entity, Focusable, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window, div, px,
};

pub(super) fn settings_group(owner: &Entity<Fulgur>) -> SettingGroup {
    let owner = owner.clone();
    SettingGroup::new()
        .title(tr("File extension colors", "파일 확장자별 색상"))
        .items(vec![SettingItem::render(move |_, _, cx| {
            let mut chips = h_flex().w_full().flex_wrap().gap_2();
            for (ext, key) in &owner.read(cx).settings.app_settings.extension_colors {
                let color = resolve_color(key, cx).unwrap_or(cx.theme().foreground);
                let owner = owner.clone();
                let ext = ext.clone();
                chips = chips.child(
                    Button::new(SharedString::from(format!("ext-color-{ext}")))
                        .small()
                        .outline()
                        .child(div().size(px(10.)).rounded_full().bg(color))
                        .label(format!(".{ext}"))
                        .on_click(move |_, window, cx| {
                            edit_color(&owner, Some(&ext), window, cx);
                        }),
                );
            }
            let owner = owner.clone();
            chips
                .child(
                    Button::new("add-extension-color")
                        .small()
                        .label(tr("Add extension…", "확장자 추가…"))
                        .on_click(move |_, window, cx| edit_color(&owner, None, window, cx)),
                )
                .into_any_element()
        })])
}

fn edit_color(owner: &Entity<Fulgur>, extension: Option<&str>, window: &mut Window, cx: &mut App) {
    let initial = extension
        .and_then(|ext| {
            owner
                .read(cx)
                .settings
                .app_settings
                .extension_colors
                .get(ext)
        })
        .and_then(|key| resolve_color(key, cx))
        .unwrap_or(cx.theme().blue);
    let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(initial));
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("e.g. txt", "예: txt")));
    let extension = extension.map(str::to_owned);
    let owner = owner.clone();
    let focus_input = std::cell::Cell::new(extension.is_none());
    window.open_alert_dialog(cx, move |dialog, window, cx| {
        if focus_input.replace(false) {
            window.focus(&input.read(cx).focus_handle(cx), cx);
        }
        let dialog = dialog.title(tr("File extension color", "파일 확장자 색상"));
        let dialog = if let Some(ext) = &extension {
            let owner = owner.clone();
            let ext = ext.clone();
            dialog.child(
                h_flex().justify_between().child(format!(".{ext}")).child(
                    Button::new("remove-extension-color")
                        .debug_selector(|| "remove-extension-color".into())
                        .small()
                        .ghost()
                        .label(tr("Remove color", "색상 제거"))
                        .on_click(move |_, window, cx| {
                            if save_color(&owner, &ext, None, cx) {
                                window.close_dialog(cx);
                            }
                        }),
                ),
            )
        } else {
            dialog
                .child(tr("Extension", "확장자"))
                .child(Input::new(&input))
        };
        let ext = extension.clone();
        let owner = owner.clone();
        let picker = picker.clone();
        let input = input.clone();
        dialog
            .child(ColorPicker::new(&picker).label(tr("Color", "색상")))
            .keyboard(true)
            .button_props(
                DialogButtonProps::default()
                    .show_cancel(true)
                    .ok_text(tr("Save", "저장"))
                    .cancel_text(tr("Cancel", "취소")),
            )
            .on_ok(move |_, window, cx| {
                let Some(extension) = ext
                    .clone()
                    .or_else(|| normalize_extension(&input.read(cx).value()))
                else {
                    window.push_notification(
                        (
                            NotificationType::Error,
                            tr(
                                "Enter a single file extension, such as txt.",
                                "txt처럼 파일 확장자 하나를 입력하세요.",
                            ),
                        ),
                        cx,
                    );
                    return false;
                };
                let value = picker.read(cx).value().map(|color| color.to_hex());
                save_color(&owner, &extension, value, cx)
            })
    });
}

fn save_color(owner: &Entity<Fulgur>, ext: &str, color: Option<String>, cx: &mut App) -> bool {
    owner.update(cx, |this, cx| {
        let colors = &mut this.settings.app_settings.extension_colors;
        let previous = if let Some(color) = color {
            colors.insert(ext.to_owned(), color)
        } else {
            colors.remove(ext)
        };
        if this.update_and_propagate_settings(cx).is_ok() {
            return true;
        }
        let colors = &mut this.settings.app_settings.extension_colors;
        if let Some(previous) = previous {
            colors.insert(ext.to_owned(), previous);
        } else {
            colors.remove(ext);
        }
        false
    })
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use crate::{
        fulgur::settings::file_colors::file_name_color, test_support::setup_fulgur_with_root,
    };
    use gpui_kit::{Modifiers, TestAppContext};

    #[gpui_kit::test]
    fn add_and_remove_extension_in_settings_dialog(cx: &mut TestAppContext) {
        let (owner, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            edit_color(&owner, None, window, cx);
            window.draw(cx).clear(cx);
        });
        view.simulate_input(".AbC");
        view.simulate_keystrokes("enter");
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            let color = file_name_color("sample.ABC", false, cx).unwrap();
            assert_eq!(color.to_hex(), cx.theme().blue.to_hex());
            edit_color(&owner, Some("abc"), window, cx);
            window.draw(cx).clear(cx);
        });
        let remove = view
            .debug_bounds("remove-extension-color")
            .expect("remove button");
        view.simulate_click(remove.center(), Modifiers::none());
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert!(file_name_color("sample.ABC", false, cx).is_none());
        });
    }
}
