use super::{EncodedContents, encode_for_save, read_document};
use crate::fulgur::files::line_ending::LineEnding;
use crate::fulgur::{Fulgur, editor_tab::replace_editor_text, i18n::tr, ui::tabs::tab::TabId};
use gpui_kit::component::{
    WindowExt, button::Button, dialog::DialogButtonProps, h_flex, notification::NotificationType,
    v_flex,
};
use gpui_kit::{Context, ParentElement, SharedString, Window};

impl Fulgur {
    pub(crate) fn select_file_encoding(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.get_active_editor_tab(cx) else {
            return;
        };
        let id = tab.id;
        let view = cx.entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let mut rows = v_flex();
            for label in ["UTF-8", "UTF-8-BOM", "UTF-16LE", "UTF-16BE", "EUC-KR"] {
                let reopen = view.clone();
                let convert = view.clone();
                let name = if label == "EUC-KR" {
                    "EUC-KR / CP949"
                } else {
                    label
                };
                rows = rows.child(
                    h_flex()
                        .child(Button::new(label).label(name).on_click(move |_, w, cx| {
                            w.close_dialog(cx);
                            reopen.update(cx, |this, cx| this.reopen_encoding(id, label, w, cx));
                        }))
                        .child(
                            Button::new(SharedString::from(format!("convert-{label}")))
                                .label(tr("Convert…", "변환…"))
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let owner = convert.clone();
                                    w.open_alert_dialog(cx, move |dialog, _, _| {
                                        let owner = owner.clone();
                                        dialog
                                            .title(format!(
                                                "{} {name}",
                                                tr("Save as", "저장 인코딩")
                                            ))
                                            .child(tr(
                                                "Save the current text in this encoding?",
                                                "현재 내용을 이 인코딩으로 저장할까요?",
                                            ))
                                            .button_props(
                                                DialogButtonProps::default().show_cancel(true),
                                            )
                                            .on_ok(move |_, w, cx| {
                                                owner.update(cx, |this, cx| {
                                                    this.convert_encoding(id, label, w, cx);
                                                });
                                                true
                                            })
                                    });
                                }),
                        ),
                );
            }
            dialog
                .title(tr("Reopen with encoding", "인코딩을 선택해 다시 열기"))
                .child(rows)
        });
    }

    fn reopen_encoding(
        &self,
        id: TabId,
        label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.editor_tab(id, cx) else {
            return;
        };
        if tab.modified || tab.large_file || tab.awaiting_content {
            Self::encoding_notice(
                window,
                cx,
                tr(
                    "Save edits before reopening this file.",
                    "다시 열기 전에 변경 내용을 저장하세요.",
                ),
            );
            return;
        }
        let revision = tab.content_revision(cx);
        let path = tab.file_path().cloned();
        let buffer = tab.content.read(cx).text().clone();
        let current = tab.encoding.clone();
        let line_ending = tab.line_ending;
        let lossy = tab.lossy_decode;
        let original_path = path.clone();
        let worker = cx.background_executor().spawn(async move {
            let bytes = if let Some(path) = path {
                read_document(std::fs::File::open(path)?)?
            } else {
                anyhow::ensure!(
                    !lossy,
                    "{}",
                    tr(
                        "Reload the original bytes or open a local copy.",
                        "원본을 다시 불러오거나 로컬 복사본을 여세요.",
                    )
                );
                let EncodedContents::Encoded(bytes) =
                    encode_for_save(&buffer.to_string(), &current, line_ending)
                else {
                    anyhow::bail!(
                        "{}",
                        tr(
                            "Original bytes are unavailable.",
                            "원본 바이트를 확인할 수 없습니다.",
                        )
                    );
                };
                bytes
            };
            let codec = encoding_rs::Encoding::for_label(if label == "UTF-8-BOM" {
                b"UTF-8"
            } else {
                label.as_bytes()
            })
            .expect("listed encoding");
            let (text, lossy) = codec.decode_with_bom_removal(&bytes);
            let (text, ending) = LineEnding::normalize(text.into_owned());
            anyhow::ensure!(
                !lossy
                    && matches!(encode_for_save(&text, label, ending),
                    EncodedContents::Encoded(encoded) if encoded == bytes),
                "{}",
                tr(
                    "These bytes do not round-trip in this encoding.",
                    "이 인코딩으로 원본 바이트를 보존할 수 없습니다.",
                )
            );
            anyhow::Ok((text, ending))
        });
        cx.spawn_in(window, async move |view, w| {
            let result = worker.await;
            w.update(|w, cx| {
                view.update(cx, |this, cx| {
                    let Some(tab) = this.editor_tab(id, cx) else {
                        return;
                    };
                    if tab.content_revision(cx) != revision
                        || tab.file_path() != original_path.as_ref()
                    {
                        return;
                    }
                    match result {
                        Ok((text, line_ending)) => {
                            this.update_editor_tab(id, cx, |tab, cx| {
                                tab.content.update(cx, |state, cx| {
                                    replace_editor_text(state, &text, w, cx);
                                });
                                label.clone_into(&mut tab.encoding);
                                tab.lossy_decode = false;
                                tab.adopt_line_ending(line_ending);
                                tab.set_original_content_from_str(&text);
                                tab.modified = false;
                                cx.notify();
                            });
                        }
                        Err(e) => w.push_notification(
                            (NotificationType::Warning, SharedString::from(e.to_string())),
                            cx,
                        ),
                    }
                })
            })??;
            anyhow::Ok(())
        })
        .detach();
    }

    fn convert_encoding(
        &mut self,
        id: TabId,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.editor_tab(id, cx) else {
            return;
        };
        if tab.blocks_user_edits() {
            Self::encoding_notice(
                window,
                cx,
                tr("This file is read-only.", "읽기 전용 파일입니다."),
            );
            return;
        }
        if !matches!(
            encode_for_save(
                &tab.content.read(cx).text().to_string(),
                label,
                tab.line_ending
            ),
            EncodedContents::Encoded(_)
        ) {
            Self::encoding_notice(
                window,
                cx,
                tr(
                    "This encoding cannot represent the text.",
                    "이 인코딩으로 표현할 수 없는 글자가 있습니다.",
                ),
            );
            return;
        }
        let Some(index) = self.tab_index_of(id, cx) else {
            return;
        };
        self.set_active_tab(index, window, cx);
        self.update_editor_tab(id, cx, |tab, cx| {
            label.clone_into(&mut tab.encoding);
            tab.lossy_decode = false;
            tab.modified = true;
            cx.notify();
        });
        self.save_file(window, cx);
    }

    fn encoding_notice(window: &mut Window, cx: &mut gpui_kit::App, message: &'static str) {
        window.push_notification((NotificationType::Warning, SharedString::from(message)), cx);
    }
}
