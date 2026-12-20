// Modified for Funiz Editor. Original Fulgur license and notices apply.
use crate::fulgur::Fulgur;
use gpui_kit::Context;

const LEVELS: [u16; 12] = [50, 60, 75, 90, 100, 110, 125, 150, 175, 200, 250, 300];
const DEFAULT_LEVEL: usize = 4;

#[derive(Clone, Copy)]
pub(super) enum DocumentZoomAction {
    Out,
    Reset,
    In,
}

/// A window-local magnification shared by the editor and Markdown preview.
pub(in crate::fulgur) struct DocumentZoom {
    level: usize,
}

impl Default for DocumentZoom {
    fn default() -> Self {
        Self {
            level: DEFAULT_LEVEL,
        }
    }
}

impl DocumentZoom {
    pub(super) fn percent(&self) -> u16 {
        LEVELS[self.level]
    }

    pub(super) fn scale(&self) -> f32 {
        f32::from(self.percent()) / 100.
    }

    pub(super) fn can_change(&self, action: DocumentZoomAction) -> bool {
        self.next_level(action) != self.level
    }

    fn next_level(&self, action: DocumentZoomAction) -> usize {
        match action {
            DocumentZoomAction::Out => self.level.saturating_sub(1),
            DocumentZoomAction::Reset => DEFAULT_LEVEL,
            DocumentZoomAction::In => (self.level + 1).min(LEVELS.len() - 1),
        }
    }
}

impl Fulgur {
    pub(super) fn change_document_zoom(
        &mut self,
        action: DocumentZoomAction,
        cx: &mut Context<Self>,
    ) {
        let level = self.document_zoom.next_level(action);
        if level != self.document_zoom.level {
            self.document_zoom.level = level;
            cx.notify();
        }
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::super::document_bar::Mode;
    use crate::fulgur::editor_tab::replace_editor_text;
    use crate::fulgur::languages::supported_languages::SupportedLanguage;
    use crate::fulgur::settings::MarkdownPreviewMode;
    use crate::test_support::{open_rendered_window, setup_test_globals_with};
    use core::prelude::v1::test;
    use gpui_kit::{Modifiers, TestAppContext, VisualTestContext, px, size};

    #[gpui_kit::test]
    fn document_zoom_buttons_resize_source_and_markdown(cx: &mut TestAppContext) {
        setup_test_globals_with(cx, |settings| {
            settings.editor_settings.markdown_settings.preview_mode =
                MarkdownPreviewMode::DedicatedTab;
        });
        let (app, _, mut view) = open_rendered_window(cx);
        let content = view.update(|_, cx| {
            app.read(cx)
                .get_active_editor_tab(cx)
                .unwrap()
                .content
                .clone()
        });
        let click = |view: &mut VisualTestContext, selector| {
            let bounds = view.debug_bounds(selector).expect("zoom button");
            view.simulate_click(bounds.center(), Modifiers::none());
            view.run_until_parked();
        };
        let line_height = |view: &mut VisualTestContext| {
            view.update(|_, cx| content.read(cx).line_height().unwrap())
        };
        let math_width = |view: &mut VisualTestContext| {
            view.debug_bounds("markdown-inline-math")
                .unwrap()
                .size
                .width
        };
        let percent = |view: &mut VisualTestContext| {
            view.update(|_, cx| app.read(cx).document_zoom.percent())
        };
        let normal_height = line_height(&mut view);

        click(&mut view, "document-zoom-in");
        assert_eq!(percent(&mut view), 110);
        assert!(line_height(&mut view) > normal_height);

        view.update(|window, cx| {
            app.update(cx, |app, cx| {
                let tab_id = app.get_active_editor_tab(cx).unwrap().id;
                app.update_active_editor_tab(cx, |tab, _| {
                    tab.language = SupportedLanguage::Markdown;
                });
                content.update(cx, |editor, cx| {
                    replace_editor_text(editor, "# Heading\n\nFormula $E=mc^2$.", window, cx);
                });
                app.markdown_modes.insert(tab_id, Mode::Split);
                cx.notify();
            });
        });
        view.run_until_parked();
        let enlarged_width = math_width(&mut view);
        click(&mut view, "document-zoom-reset");
        assert_eq!(percent(&mut view), 100);
        assert_eq!(line_height(&mut view), normal_height);
        let normal_width = math_width(&mut view);
        assert!(normal_width < enlarged_width);

        view.simulate_resize(size(px(320.), px(800.)));
        view.run_until_parked();
        let sync_scroll = view.debug_bounds("markdown-sync-scroll").unwrap();
        let zoom_out = view.debug_bounds("document-zoom-out").unwrap();
        assert!(sync_scroll.right() <= zoom_out.left());
        assert!(sync_scroll.bottom() <= view.debug_bounds("workspace-editor").unwrap().top());
        view.simulate_resize(size(px(1280.), px(800.)));
        view.run_until_parked();

        view.update(|_, cx| {
            app.update(cx, |app, cx| {
                let tab_id = app.get_active_editor_tab(cx).unwrap().id;
                app.markdown_modes.insert(tab_id, Mode::Preview);
                cx.notify();
            });
        });
        view.run_until_parked();
        click(&mut view, "document-zoom-out");
        assert_eq!(percent(&mut view), 90);
        assert!(math_width(&mut view) < normal_width);

        view.update(|window, cx| {
            app.update(cx, |app, cx| app.open_markdown_preview_tab(window, cx));
        });
        view.run_until_parked();
        let dedicated_width = math_width(&mut view);
        click(&mut view, "document-zoom-in");
        assert_eq!(percent(&mut view), 100);
        assert!(math_width(&mut view) > dedicated_width);
    }
}
