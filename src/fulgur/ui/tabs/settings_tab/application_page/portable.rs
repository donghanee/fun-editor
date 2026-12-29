// Modified for Fun Editor. Original Fulgur license and notices apply.
use crate::fulgur::utils::{crypto_helper::SECRETS_FILE_NAME, portable};
use gpui_kit::component::{
    ActiveTheme,
    label::Label,
    setting::{SettingField, SettingItem},
};
use gpui_kit::{App, SharedString, Styled};

/// Build the read-only row telling where a portable Fulgur keeps its data.
///
/// ### Returns
/// - `Some(SettingItem)`: The row, when the process runs in portable mode
/// - `None`: The process uses the regular user profile layout
pub(super) fn portable_mode_item() -> Option<SettingItem> {
    let data_dir = SharedString::from(portable::layout()?.data_dir().display().to_string());
    Some(
        SettingItem::new(
            crate::fulgur::i18n::text("Portable Mode"),
            SettingField::render(move |_options, _window, cx: &mut App| {
                Label::new(data_dir.clone())
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
            }),
        )
        .description(crate::fulgur::i18n::format(
            format_args!(
                "Settings, session and sync secrets are stored in this folder. Sync secrets are \
                 not encrypted ({SECRETS_FILE_NAME}): keep the drive safe, and revoke this device \
                 from another one if the drive is lost."
            ),
            format_args!(
                "설정, 세션, 동기화 비밀 값이 이 폴더에 저장됩니다. 동기화 비밀 값은 암호화되지 \
                 않으므로({SECRETS_FILE_NAME}) 드라이브를 안전하게 보관하고, 드라이브를 잃어버리면 \
                 다른 기기에서 이 기기를 해지하세요."
            ),
        )),
    )
}
