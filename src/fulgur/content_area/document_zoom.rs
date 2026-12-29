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
    use gpui_kit::{
        Modifiers, Pixels, ScrollDelta, ScrollEvent, Size, TestAppContext, VisualTestContext,
        point, px, size,
    };

    fn click(view: &mut VisualTestContext, selector: &'static str) {
        let bounds = view.debug_bounds(selector).expect("zoom button");
        view.simulate_click(bounds.center(), Modifiers::none());
        view.run_until_parked();
    }

    fn assert_scaled(
        view: &mut VisualTestContext,
        selector: &'static str,
        base: Size<Pixels>,
        zoom: f32,
    ) {
        let actual = view
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector} at {zoom}×"))
            .size;
        assert!(
            (actual.width - base.width * zoom).abs() <= px(2.)
                && (actual.height - base.height * zoom).abs() <= px(2.),
            "{selector}: expected {base:?} × {zoom}, got {actual:?}"
        );
    }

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
                    replace_editor_text(
                        editor,
                        "에너지 $E=mc^2$와 수열의 합\n\n$$\\frac{a}{b}$$\n\n~~~mermaid\nflowchart LR\nA --> B\n~~~",
                        window,
                        cx,
                    );
                });
                app.markdown_modes.insert(tab_id, Mode::Split);
                cx.notify();
            });
        });
        view.run_until_parked();
        let enlarged_width = math_width(&mut view);
        let display = "markdown-display-math";
        let diagram = "markdown-flowchart-image";
        let enlarged_display = view.debug_bounds(display).unwrap().size;
        let enlarged_diagram = view.debug_bounds(diagram).unwrap().size;
        click(&mut view, "document-zoom-reset");
        assert_eq!(percent(&mut view), 100);
        assert_eq!(line_height(&mut view), normal_height);
        let normal_width = math_width(&mut view);
        assert!(normal_width < enlarged_width);
        assert_scaled(&mut view, display, enlarged_display, 1. / 1.1);
        assert_scaled(&mut view, diagram, enlarged_diagram, 1. / 1.1);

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
        assert_scaled(&mut view, display, enlarged_display, 0.9 / 1.1);
        assert_scaled(&mut view, diagram, enlarged_diagram, 0.9 / 1.1);

        view.update(|window, cx| {
            app.update(cx, |app, cx| app.open_markdown_preview_tab(window, cx));
        });
        view.run_until_parked();
        let dedicated_width = math_width(&mut view);
        click(&mut view, "document-zoom-in");
        assert_eq!(percent(&mut view), 100);
        assert!(math_width(&mut view) > dedicated_width);
        assert_scaled(&mut view, display, enlarged_display, 1. / 1.1);
        assert_scaled(&mut view, diagram, enlarged_diagram, 1. / 1.1);

        // An inline equation without descenders must not revert to raw TeX
        // when its height rounds down on a particular screen or zoom step.
        let inline = "markdown-inline-math";
        let base = view.debug_bounds(inline).unwrap().size;
        for density in [1., 2.] {
            view.simulate_scale_factor_change(density);
            for (level, percent) in super::LEVELS.into_iter().enumerate() {
                view.update(|_, cx| {
                    app.update(cx, |app, cx| {
                        app.document_zoom.level = level;
                        cx.notify();
                    });
                });
                view.run_until_parked();
                assert_scaled(&mut view, inline, base, f32::from(percent) / 100.);
            }
        }
    }

    #[gpui_kit::test]
    fn document_zoom_scales_wide_blocks_past_the_split_column(cx: &mut TestAppContext) {
        setup_test_globals_with(cx, |_| {});
        let (app, _, mut view) = open_rendered_window(cx);
        view.simulate_resize(size(px(640.), px(960.)));
        view.update(|window, cx| {
            app.update(cx, |app, cx| {
                let id = app.get_active_editor_tab(cx).unwrap().id;
                app.update_active_editor_tab(cx, |tab, cx| {
                    tab.language = SupportedLanguage::Markdown;
                    tab.content.update(cx, |editor, cx| {
                        replace_editor_text(
                            editor,
                            r"~~~rust
let x = 1;
let y = 2;
~~~

\[a+b+c+d+e+f+g+h+i+j+k+l+m+n+o+p+q+r+s+t+u+v+w+x+y+z\]

~~~mermaid
flowchart LR
A --> B --> C --> D --> E --> F --> G --> H
~~~",
                            window,
                            cx,
                        );
                    });
                });
                app.markdown_modes.insert(id, Mode::Split);
                cx.notify();
            });
        });
        view.run_until_parked();
        let list = view.update(|_, cx| {
            app.read(cx)
                .active_markdown_preview_state(cx)
                .unwrap()
                .read(cx)
                .list_state()
                .clone()
        });
        let code_height = || list.bounds_for_item(0).unwrap().size.height;
        let normal_code = code_height();
        let blocks = [
            ("markdown-display-math", "markdown-display-math-scroll"),
            ("markdown-flowchart-image", "markdown-flowchart-scroll"),
        ]
        .map(|(image, scroll)| (image, scroll, view.debug_bounds(image).unwrap().size));
        for _ in 0..3 {
            click(&mut view, "document-zoom-in");
        }
        assert!(code_height() > normal_code);
        let column = view.debug_bounds("markdown-preview-column").unwrap();
        for (image, scroll, base) in blocks {
            assert_scaled(&mut view, image, base, 1.5);
            let viewport = view.debug_bounds(scroll).unwrap();
            let enlarged = view.debug_bounds(image).unwrap();
            assert!(viewport.size.width <= column.size.width);
            assert!(enlarged.size.width > viewport.size.width);
            assert!((enlarged.left() - viewport.left()).abs() <= px(1.));
            view.simulate_event(ScrollEvent {
                position: viewport.center(),
                delta: ScrollDelta::Pixels(point(px(-40.), px(0.))),
                ..Default::default()
            });
            view.run_until_parked();
            assert_eq!(
                view.debug_bounds(image).unwrap().left(),
                enlarged.left() - px(40.)
            );
        }

        click(&mut view, "document-zoom-reset");
        assert_eq!(code_height(), normal_code);
        for (image, _, base) in blocks {
            assert_scaled(&mut view, image, base, 1.);
            assert!(
                (view.debug_bounds(image).unwrap().center().x - column.center().x).abs() <= px(1.)
            );
        }
        for _ in 0..4 {
            click(&mut view, "document-zoom-out");
        }
        assert!(code_height() < normal_code);
        for (image, _, base) in blocks {
            assert_scaled(&mut view, image, base, 0.5);
        }
    }
}
