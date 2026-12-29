// Modified for Funiz Editor. Original Fulgur license and notices apply.
use gpui_kit::component::{Icon, WindowExt, h_flex, link::Link};
use gpui_kit::{App, ParentElement, Styled, Window, div, img, px};

use crate::fulgur::ui::icons::CustomIcon;

const WEBSITE_URL: &str = "https://labs.funiz.com/";
const REPOSITORY_URL: &str = env!("CARGO_PKG_REPOSITORY");
const PRIVACY_POLICY_URL: &str = "https://labs.funiz.com/fun-editor/privacy/";

/// Get the Privacy Policy link label in the UI language.
///
/// ### Returns
/// - `&'static str`: The localized link label
fn privacy_policy_label() -> &'static str {
    crate::fulgur::i18n::tr("Privacy Policy", "개인정보 처리방침")
}

/// Show the about dialog
///
/// ### Arguments
/// - `window`: The window context
/// - `cx`: The application context
pub fn about(window: &mut Window, cx: &mut App) {
    window.open_alert_dialog(cx, |modal, _window, _cx| {
        modal
            .keyboard(true)
            .title(div().text_center().child("Fun Editor"))
            .child(
                gpui_kit::component::v_flex()
                    .gap_4()
                    .items_center()
                    .child(img("assets/icon_square.png").w(px(200.0)).h(px(200.0)))
                    .child(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(CustomIcon::Globe))
                            .child(
                                Link::new("website-link")
                                    .href(WEBSITE_URL)
                                    .child(WEBSITE_URL),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(CustomIcon::GitHub))
                            .child(
                                Link::new("repository-link")
                                    .href(REPOSITORY_URL)
                                    .child(REPOSITORY_URL),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(CustomIcon::Info))
                            .child(
                                Link::new("privacy-policy-link")
                                    .href(PRIVACY_POLICY_URL)
                                    .child(privacy_policy_label()),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(CustomIcon::GitHub))
                            .child(
                                Link::new("github-link")
                                    .href("https://github.com/fulgur-app/Fulgur")
                                    .child("Based on Fulgur (Apache License 2.0)"),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Icon::new(CustomIcon::File))
                            .child(
                                Link::new("license-link")
                                    .href("http://www.apache.org/licenses/LICENSE-2.0")
                                    .child("http://www.apache.org/licenses/LICENSE-2.0"),
                            ),
                    ),
            )
    });
}
