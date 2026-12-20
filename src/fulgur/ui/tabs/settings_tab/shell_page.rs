// Modified for Funiz Editor. Original Fulgur license and notices apply.
use super::editor_page::number_field::make_number_field;
use crate::fulgur::{Fulgur, i18n::tr, settings::ShellSettings};
use gpui_kit::component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
};
use gpui_kit::{App, Entity};

/// Convert a number-input value to a keepalive interval inside the allowed range.
///
/// ### Arguments
/// - `val`: The value entered in the number input
///
/// ### Returns
/// - `u32`: Whole seconds between `MIN_KEEPALIVE_INTERVAL_SECS` and `MAX_KEEPALIVE_INTERVAL_SECS`
// The value is rounded and clamped to 5..=600 first, so the cast is exact.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn keepalive_interval_from(val: f64) -> u32 {
    val.round().clamp(
        f64::from(ShellSettings::MIN_KEEPALIVE_INTERVAL_SECS),
        f64::from(ShellSettings::MAX_KEEPALIVE_INTERVAL_SECS),
    ) as u32
}

/// Convert a number-input value to a scrollback length inside the allowed range.
///
/// ### Arguments
/// - `val`: The value entered in the number input
///
/// ### Returns
/// - `usize`: Whole lines between 0 and `MAX_SCROLLBACK_LINES`
// The value is rounded and clamped to 0..=20000 first, so the casts are exact.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn scrollback_lines_from(val: f64) -> usize {
    val.round()
        .clamp(0.0, ShellSettings::MAX_SCROLLBACK_LINES as f64) as usize
}

/// Store edited shell settings and notify other windows.
///
/// ### Arguments
/// - `entity`: The Fulgur entity
/// - `cx`: The application context
/// - `edit`: Applies the change to the shell settings
fn save_shell_settings(
    entity: &Entity<Fulgur>,
    cx: &mut App,
    edit: impl FnOnce(&mut ShellSettings),
) {
    entity.update(cx, |this, cx| {
        edit(&mut this.settings.shell_settings);
        if let Err(e) = this.update_and_propagate_settings(cx) {
            log::error!("Failed to save settings: {e}");
        }
    });
}

/// Create the Connection group: SSH keepalive switch and interval.
///
/// ### Arguments
/// - `entity`: The Fulgur entity
/// - `defaults`: The default shell settings, used for reset values
/// - `keepalive_enabled`: Whether keepalive is on; the interval is disabled when it is off
///
/// ### Returns
/// - `SettingGroup`: The Connection settings group
fn connection_group(
    entity: &Entity<Fulgur>,
    defaults: &ShellSettings,
    keepalive_enabled: bool,
) -> SettingGroup {
    SettingGroup::new()
        .title(tr("Connection", "연결"))
        .items(vec![
            SettingItem::new(
                tr("Keep Connection Alive", "연결 유지"),
                SettingField::switch(
                    {
                        let entity = entity.clone();
                        move |cx: &App| entity.read(cx).settings.shell_settings.keepalive_enabled
                    },
                    {
                        let entity = entity.clone();
                        move |val: bool, cx: &mut App| {
                            save_shell_settings(&entity, cx, |shell| {
                                shell.keepalive_enabled = val;
                            });
                        }
                    },
                )
                .default_value(defaults.keepalive_enabled),
            )
            .description(tr(
                "Send periodic SSH traffic to help keep idle connections open. Applies to new and reconnected shells.",
                "유휴 상태에서 SSH 연결이 유지되도록 주기적으로 메시지를 보냅니다. 새로 열거나 재연결한 셸부터 적용됩니다.",
            )),
            SettingItem::new(
                tr("Keepalive Interval (seconds)", "연결 유지 간격(초)"),
                make_number_field(
                    "shell-keepalive-interval".into(),
                    &NumberFieldOptions {
                        min: f64::from(ShellSettings::MIN_KEEPALIVE_INTERVAL_SECS),
                        max: f64::from(ShellSettings::MAX_KEEPALIVE_INTERVAL_SECS),
                        step: 5.0,
                    },
                    {
                        let entity = entity.clone();
                        move |cx: &App| {
                            f64::from(
                                entity
                                    .read(cx)
                                    .settings
                                    .shell_settings
                                    .keepalive_interval_secs,
                            )
                        }
                    },
                    {
                        let entity = entity.clone();
                        move |val: f64, cx: &mut App| {
                            let secs = keepalive_interval_from(val);
                            save_shell_settings(&entity, cx, |shell| {
                                shell.keepalive_interval_secs = secs;
                            });
                        }
                    },
                ),
            )
            .disabled(!keepalive_enabled)
            .description(tr(
                "Seconds between keepalive messages (5-600).",
                "연결 유지 메시지를 보내는 간격입니다(5~600초).",
            )),
        ])
}

/// Create the Terminal group: scrollback length.
///
/// ### Arguments
/// - `entity`: The Fulgur entity
///
/// ### Returns
/// - `SettingGroup`: The Terminal settings group
fn terminal_group(entity: &Entity<Fulgur>) -> SettingGroup {
    SettingGroup::new()
        .title(tr("Terminal", "터미널"))
        .items(vec![
            SettingItem::new(
                tr("Scrollback Lines", "스크롤백 줄 수"),
                make_number_field(
                    "shell-scrollback-lines".into(),
                    &NumberFieldOptions {
                        min: 0.0,
                        // 20000 is exactly representable as f64.
                        #[allow(clippy::cast_precision_loss)]
                        max: ShellSettings::MAX_SCROLLBACK_LINES as f64,
                        step: 500.0,
                    },
                    {
                        let entity = entity.clone();
                        move |cx: &App| {
                            // At most 20000; the f64 cast is exact.
                            #[allow(clippy::cast_precision_loss)]
                            let lines =
                                entity.read(cx).settings.shell_settings.scrollback_lines as f64;
                            lines
                        }
                    },
                    {
                        let entity = entity.clone();
                        move |val: f64, cx: &mut App| {
                            let lines = scrollback_lines_from(val);
                            save_shell_settings(&entity, cx, |shell| {
                                shell.scrollback_lines = lines;
                            });
                        }
                    },
                ),
            )
            .description(tr(
                "Lines of earlier output kept for scrolling back (0-20000). Applies to new and reconnected shells.",
                "위로 스크롤해 다시 볼 수 있는 이전 출력 줄 수입니다(0~20000). 새로 열거나 재연결한 셸부터 적용됩니다.",
            )),
        ])
}

/// Create the Shell settings page
///
/// ### Arguments
/// - `entity`: The Fulgur entity
/// - `keepalive_enabled`: The current keepalive switch, which enables the interval field
///
/// ### Returns
/// - `SettingPage`: The Shell settings page
pub fn create_shell_page(entity: &Entity<Fulgur>, keepalive_enabled: bool) -> SettingPage {
    let defaults = ShellSettings::default();
    SettingPage::new(tr("Shell", "셸"))
        .default_open(true)
        .groups(vec![
            connection_group(entity, &defaults, keepalive_enabled),
            terminal_group(entity),
        ])
}

#[cfg(test)]
mod tests {
    use super::{keepalive_interval_from, scrollback_lines_from};
    use crate::fulgur::settings::ShellSettings;

    #[test]
    fn keepalive_interval_stays_in_range() {
        assert_eq!(
            keepalive_interval_from(0.0),
            ShellSettings::MIN_KEEPALIVE_INTERVAL_SECS
        );
        assert_eq!(keepalive_interval_from(29.6), 30);
        assert_eq!(
            keepalive_interval_from(1e9),
            ShellSettings::MAX_KEEPALIVE_INTERVAL_SECS
        );
    }

    #[test]
    fn scrollback_lines_stay_in_range() {
        assert_eq!(scrollback_lines_from(-10.0), 0);
        assert_eq!(scrollback_lines_from(2000.4), 2000);
        assert_eq!(
            scrollback_lines_from(1e9),
            ShellSettings::MAX_SCROLLBACK_LINES
        );
    }
}
