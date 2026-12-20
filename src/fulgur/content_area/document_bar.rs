// Modified for Funiz Editor. Original Fulgur license and notices apply.
use super::document_zoom::DocumentZoomAction;
use crate::fulgur::{
    Fulgur,
    i18n::tr,
    languages::supported_languages::SupportedLanguage,
    ui::tabs::{
        editor_tab::{CsvViewMode, EditorTab},
        tab::{Tab, TabId},
    },
};
use gpui_kit::base::text::TextViewState;
use gpui_kit::component::{
    ActiveTheme, Disableable, Selectable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{EditorState, Position},
    scroll::ScrollableElement,
};
use gpui_kit::{
    App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Styled, Window, div, px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::fulgur) enum Mode {
    Source,
    Preview,
    Split,
}

impl Fulgur {
    /// Render the bar above the active document: Markdown view controls on the
    /// left (when applicable) and the document zoom group on the right.
    ///
    /// ### Returns
    /// - `Some(AnyElement)`: For editor tabs (except a CSV grid) and dedicated Markdown previews
    /// - `None`: For settings and shell tabs, CSV grids, or when there is no active tab
    pub(in crate::fulgur) fn document_bar(
        &self,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let tab = self.active_tab(cx)?;
        let controls = match tab {
            Tab::Editor(editor) if is_csv_grid(editor) => return None,
            Tab::Editor(editor)
                if editor.language == SupportedLanguage::Markdown && !editor.large_file =>
            {
                Some(self.markdown_controls(editor, cx))
            }
            Tab::Editor(_) | Tab::MarkdownPreview(_) => None,
            Tab::Settings(_) | Tab::Shell(_) => return None,
        };
        let bar = h_flex()
            .w_full()
            .px_2()
            .py_0p5()
            .gap_1()
            .min_h_8()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                // The left group wraps onto extra rows on narrow windows, so every
                // Markdown action stays reachable while the zoom group holds the
                // right edge. At normal widths it stays a single row.
                h_flex().flex_1().min_w_0().gap_1().children(controls),
            )
            .child(self.zoom_controls(cx));
        Some(bar.into_any_element())
    }

    /// Soft wrap applies only when the source editor is on screen.
    pub(crate) fn can_toggle_soft_wrap(&self, cx: &App) -> bool {
        self.get_active_editor_tab(cx).is_some_and(|tab| {
            !tab.large_file && !is_csv_grid(tab) && self.document_mode(tab) != Mode::Preview
        })
    }

    pub(crate) fn toggle_soft_wrap(&mut self, cx: &mut Context<Self>) {
        if !self.can_toggle_soft_wrap(cx) {
            return;
        }
        let previous = self.settings.editor_settings.soft_wrap;
        self.settings.editor_settings.soft_wrap = !previous;
        if self.update_and_propagate_settings(cx).is_err() {
            // The writer reports the error and leaves the shared settings unchanged.
            self.settings.editor_settings.soft_wrap = previous;
        }
    }

    pub(super) fn document_mode(&self, tab: &EditorTab) -> Mode {
        if tab.language != SupportedLanguage::Markdown || tab.large_file {
            return Mode::Source;
        }
        self.markdown_modes
            .get(&tab.id)
            .copied()
            .unwrap_or_else(|| {
                if self
                    .settings
                    .editor_settings
                    .markdown_settings
                    .preview_first
                {
                    Mode::Preview
                } else if tab.show_markdown_preview
                    && self.settings.editor_settings.markdown_settings.preview_mode
                        == crate::fulgur::settings::MarkdownPreviewMode::Panel
                {
                    Mode::Split
                } else {
                    Mode::Source
                }
            })
    }

    fn markdown_controls(&self, tab: &EditorTab, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let id = tab.id;
        let mode = self.document_mode(tab);
        let mut group = h_flex().flex_1().min_w_0().flex_wrap().gap_1();
        for (next, name) in [
            (Mode::Source, tr("Source", "소스")),
            (Mode::Preview, tr("Preview", "미리보기")),
            (Mode::Split, tr("Split", "분할")),
        ] {
            group = group.child(
                Button::new(name)
                    .small()
                    .ghost()
                    .flex_shrink_0()
                    .label(name)
                    .selected(next == mode)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.markdown_modes.insert(id, next);
                        cx.notify();
                    })),
            );
        }
        if mode == Mode::Split {
            group = group.child(
                Button::new("sync-scroll")
                    .debug_selector(|| "markdown-sync-scroll".into())
                    .small()
                    .ghost()
                    .flex_shrink_0()
                    .label(tr("Sync scroll", "스크롤 연동"))
                    .selected(self.settings.editor_settings.markdown_settings.sync_scroll)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let setting =
                            &mut this.settings.editor_settings.markdown_settings.sync_scroll;
                        *setting = !*setting;
                        let _ = this.update_and_propagate_settings(cx);
                        cx.notify();
                    })),
            );
        }
        group = group.child(
            Button::new("md-headings")
                .small()
                .ghost()
                .flex_shrink_0()
                .label(tr("Contents", "목차"))
                .on_click(cx.listener(move |this, _, w, cx| this.show_headings(id, w, cx))),
        );
        if mode != Mode::Source
            && matches!(
                tab.location,
                crate::fulgur::editor_tab::TabLocation::Remote(_)
            )
        {
            group = group.child(
                div()
                    .min_w_0()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(tr(
                        "SFTP images are hidden",
                        "SFTP 이미지는 표시하지 않습니다",
                    )),
            );
        }
        group.into_any_element()
    }

    /// Right-aligned `− 100% +` group; the percentage resets the zoom level.
    fn zoom_controls(&self, cx: &Context<Self>) -> impl IntoElement {
        let percent = self.document_zoom.percent();
        let step = |id: &'static str,
                    label: &'static str,
                    name: &'static str,
                    action: DocumentZoomAction| {
            Button::new(id)
                .debug_selector(move || id.into())
                .small()
                .ghost()
                .compact()
                .label(label)
                .tooltip(name)
                .accessibility_label(name)
                .disabled(!self.document_zoom.can_change(action))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_document_zoom(action, cx);
                }))
        };
        let reset_name = tr("Reset zoom to 100%", "배율을 100%로 재설정");
        h_flex()
            .flex_shrink_0()
            .gap_0p5()
            .child(step(
                "document-zoom-out",
                "−",
                tr("Zoom out", "축소"),
                DocumentZoomAction::Out,
            ))
            .child(
                Button::new("document-zoom-reset")
                    .debug_selector(|| "document-zoom-reset".into())
                    .small()
                    .ghost()
                    .compact()
                    .min_w(px(44.))
                    .label(format!("{percent}%"))
                    .tooltip(reset_name)
                    .accessibility_label(format!(
                        "{} ({percent}%)",
                        tr("Reset zoom", "배율 재설정")
                    ))
                    .disabled(!self.document_zoom.can_change(DocumentZoomAction::Reset))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_document_zoom(DocumentZoomAction::Reset, cx);
                    })),
            )
            .child(step(
                "document-zoom-in",
                "+",
                tr("Zoom in", "확대"),
                DocumentZoomAction::In,
            ))
    }

    fn show_headings(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_entity_of(id, cx) else {
            return;
        };
        let Some(editor) = tab.read(cx).as_editor() else {
            return;
        };
        let content = editor.content.clone();
        let rope = content.read(cx).text().clone();
        let revision = editor.content_revision(cx);
        let preview = self.ensure_markdown_panel_preview(&tab, cx);
        let task = cx.background_executor().spawn(async move {
            let source = rope.to_string();
            let Ok(markdown::mdast::Node::Root(root)) = markdown::to_mdast(
                &source,
                &crate::fulgur::utils::markdown_math::parse_options(),
            ) else {
                return Vec::new();
            };
            root.children
                .into_iter()
                .filter_map(|node| {
                    let markdown::mdast::Node::Heading(heading) = node else {
                        return None;
                    };
                    let pos = heading.position?;
                    Some((
                        heading
                            .children
                            .iter()
                            .map(ToString::to_string)
                            .collect::<String>(),
                        pos.start.offset,
                        pos.start.line - 1,
                    ))
                })
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |owner, window| {
            let headings = task.await;
            window.update(|w, cx| {
                w.open_alert_dialog(cx, move |d, _, _| {
                    let mut list = div()
                        .id("document-headings")
                        .max_h(px(320.))
                        .overflow_y_scrollbar();
                    for (i, (label, offset, line)) in headings.iter().enumerate() {
                        let owner = owner.clone();
                        let content = content.clone();
                        let preview = preview.clone();
                        let offset = *offset;
                        let line = *line;
                        list = list.child(
                            Button::new(("heading", i))
                                .ghost()
                                .label(label.clone())
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let _ = owner.update(cx, |this, cx| {
                                        if this
                                            .editor_tab(id, cx)
                                            .is_none_or(|e| e.content_revision(cx) != revision)
                                        {
                                            return;
                                        }
                                        jump_to_heading(&content, line, w, cx);
                                        if let Some(preview) = &preview {
                                            let preview = preview.read(cx);
                                            let pos = preview.preview_offset(offset);
                                            reveal(&preview.view_state(), pos, cx);
                                        }
                                    });
                                }),
                        );
                    }
                    if headings.is_empty() {
                        list = list.child(tr("No headings", "제목이 없습니다"));
                    }
                    d.title(tr("Contents", "목차")).child(list)
                });
            })
        })
        .detach();
    }
}

fn jump_to_heading(
    content: &Entity<EditorState>,
    line: usize,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    content.update(cx, |s, cx| {
        s.set_cursor_position(
            Position::new(u32::try_from(line).unwrap_or(u32::MAX), 0),
            window,
            cx,
        );
    });
}
fn reveal(view: &Entity<TextViewState>, pos: usize, cx: &mut gpui_kit::App) {
    view.update(cx, |s, cx| {
        let _ = s.reveal_range(pos..pos, cx);
    });
}

/// A CSV tab currently showing its grid rather than editor text.
fn is_csv_grid(tab: &EditorTab) -> bool {
    tab.language == SupportedLanguage::Csv
        && tab.csv_view_mode == CsvViewMode::Table
        && tab.csv_table.is_some()
}
