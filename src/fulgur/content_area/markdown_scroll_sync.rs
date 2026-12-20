// Modified for Funiz Editor. Original Fulgur license and notices apply.
//! Linked vertical scrolling between the Markdown split view's editor and preview.
//!
//! The panes are synchronized from their real scroll geometry, so every way
//! of scrolling is covered: wheel and trackpad (including momentum),
//! scrollbar drags, and caret moves. Only the pane the user last worked in
//! drives the other one, so a programmatic move of the follower can never
//! feed back into the driver.

use gpui_kit::base::input::{EditorScrollbarContext, EditorScrollbarRenderer};
use gpui_kit::base::text::TextViewState;
use gpui_kit::base::{Scrollbar, ScrollbarAxis, ScrollbarHandle};
use gpui_kit::component::input::EditorState;
use gpui_kit::{
    App, Bounds, DispatchPhase, ElementId, Entity, IntoElement, MouseDownEvent, Pixels,
    ScrollEvent, Styled, WeakEntity, Window, canvas, point, px,
};
use std::rc::Rc;

/// Offsets closer than this are treated as unchanged, absorbing rounding in
/// the list's item-relative scroll position.
const SCROLL_EPSILON: f32 = 0.5;

/// One side of the split view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pane {
    Editor,
    Preview,
}

/// How far a pane has scrolled and how far it can scroll, both in pixels.
#[derive(Clone, Copy, Debug)]
struct Extent {
    offset: Pixels,
    max: Pixels,
}

impl Extent {
    /// The scrolled share of the scrollable range, from 0 (top) to 1 (end).
    fn fraction(self) -> f32 {
        (self.offset / self.max).clamp(0., 1.)
    }
}

/// Synchronization state of one split view, kept across frames.
pub(super) struct ScrollSync {
    editor: Entity<EditorState>,
    preview: Entity<TextViewState>,
    /// Whether the panes are linked; the editor's scrollbar hook is
    /// installed exactly while they are.
    linked: bool,
    /// The pane whose movement the other one follows.
    driver: Pane,
    /// The driver's scroll distance when the panes were last synchronized.
    /// `None` aligns the follower on the next synchronization.
    driver_offset: Option<Pixels>,
    /// The editor's full vertical scroll range, trailing margin included, as
    /// its scrollbar was last laid out.
    editor_range: Option<Pixels>,
}

impl ScrollSync {
    /// The editor's vertical scroll geometry from its last layout.
    fn editor_extent(&self, cx: &App) -> Option<Extent> {
        Some(Extent {
            offset: -self.editor.read(cx).scroll_offset().y,
            max: self.editor_range?,
        })
    }

    /// The preview's vertical scroll geometry from its fully measured list.
    fn preview_extent(&self, cx: &App) -> Extent {
        let list = self.preview.read(cx).list_state();
        Extent {
            offset: -list.scroll_px_offset_for_scrollbar().y,
            max: list.max_offset_for_scrollbar().y,
        }
    }
}

/// Fetch the synchronization state of the split view showing `tab`.
///
/// ### Arguments
/// - `tab`: The numeric id of the editor tab shown in the split view
/// - `editor`: The split view's editor
/// - `preview`: The split view's preview
/// - `window`: The window being rendered
/// - `cx`: The application context
///
/// ### Returns
/// - `Entity<ScrollSync>`: State that lives while the split view is rendered
pub(super) fn state(
    tab: u64,
    editor: &Entity<EditorState>,
    preview: &Entity<TextViewState>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ScrollSync> {
    let sync = window.use_keyed_state(
        ElementId::from(("markdown-sync-scroll-state", tab)),
        cx,
        |_, cx| {
            cx.on_release(|state: &mut ScrollSync, cx| {
                if state.linked {
                    state
                        .editor
                        .update(cx, |editor, _| editor.set_scrollbar_renderer(None));
                }
            })
            .detach();
            ScrollSync {
                editor: editor.clone(),
                preview: preview.clone(),
                linked: false,
                driver: Pane::Editor,
                driver_offset: None,
                editor_range: None,
            }
        },
    );
    if &sync.read(cx).preview != preview {
        sync.update(cx, |state, _| {
            state.preview = preview.clone();
            state.driver_offset = None;
        });
    }
    sync
}

/// Move the following pane to match the driving pane, if the driver moved.
///
/// Call it while rendering the split view, before the panes lay out, so the
/// follower moves in the same frame; editor moves made during layout are
/// followed from the editor's scrollbar hook. Linking the panes aligns the
/// preview to the editor; unlinked panes are left alone.
///
/// ### Arguments
/// - `sync`: The split view's synchronization state
/// - `linked`: Whether the Sync scroll toggle is on
/// - `cx`: The application context
pub(super) fn synchronize(sync: &Entity<ScrollSync>, linked: bool, cx: &mut App) {
    if sync.read(cx).linked != linked {
        let editor = sync.update(cx, |state, _| {
            state.linked = linked;
            state.driver = Pane::Editor;
            state.driver_offset = None;
            state.editor_range = None;
            state.editor.clone()
        });
        let hook = linked.then(|| observe_editor(sync.downgrade()));
        editor.update(cx, |state, _| state.set_scrollbar_renderer(hook));
    }
    if !linked {
        return;
    }
    let state = sync.read(cx);
    let Some(editor) = state.editor_extent(cx) else {
        return;
    };
    let preview = state.preview_extent(cx);
    let (lead, follower, follow) = match state.driver {
        Pane::Editor => (editor, preview, Pane::Preview),
        Pane::Preview => (preview, editor, Pane::Editor),
    };
    if lead.max <= px(0.)
        || follower.max <= px(0.)
        || state
            .driver_offset
            .is_some_and(|last| (last - lead.offset).abs() <= px(SCROLL_EPSILON))
    {
        return;
    }
    let target = follower.max * lead.fraction();
    let (editor, preview) = (state.editor.clone(), state.preview.clone());
    match follow {
        Pane::Editor => editor.update(cx, |editor, cx| {
            let current = editor.scroll_offset();
            if (current.y + target).abs() > px(SCROLL_EPSILON) {
                editor.set_scroll_offset(point(current.x, -target), cx);
            }
        }),
        Pane::Preview => preview.update(cx, |preview, cx| {
            let list = preview.list_state();
            if (list.scroll_px_offset_for_scrollbar().y + target).abs() > px(SCROLL_EPSILON) {
                list.set_offset_from_scrollbar(point(px(0.), -target));
                cx.notify();
            }
        }),
    }
    sync.update(cx, |state, _| state.driver_offset = Some(lead.offset));
}

/// Build the editor scrollbar hook that keeps a linked split view in step.
///
/// The editor keeps its scroll range private and applies caret and keyboard
/// scrolling while it lays out, after the split view rendered. Its scrollbar
/// presentation hook sees both, so the hook records the range and, when the
/// leading editor moved, synchronizes once the frame is drawn. It draws the
/// same scrollbar Base draws without a hook, and holds the state weakly
/// because the editor owns the hook.
///
/// ### Arguments
/// - `sync`: The split view's synchronization state
///
/// ### Returns
/// - `EditorScrollbarRenderer`: The hook to install on the editor
fn observe_editor(sync: WeakEntity<ScrollSync>) -> EditorScrollbarRenderer {
    Rc::new(
        move |context: EditorScrollbarContext, _: &mut Window, cx: &mut App| {
            if let Some(state) = sync.upgrade() {
                let track = context.viewport_bounds().size.height;
                let range = (context.content_size().height - track).max(px(0.));
                let offset = -context.offset().y;
                let moved = state.update(cx, |state, _| {
                    state.editor_range = Some(range);
                    state.linked
                        && state.driver == Pane::Editor
                        && state
                            .driver_offset
                            .is_none_or(|last| (last - offset).abs() > px(SCROLL_EPSILON))
                });
                if moved {
                    cx.defer(move |cx| {
                        let linked = state.read(cx).linked;
                        synchronize(&state, linked, cx);
                    });
                }
            }
            match context.axis() {
                ScrollbarAxis::Vertical => Scrollbar::vertical(&context),
                _ => Scrollbar::new(&context),
            }
            .into_any_element()
        },
    )
}

/// An invisible layer over `pane` that gives it the lead when the user
/// scrolls over it or presses a mouse button in it, scrollbar included.
///
/// The editor stops the wheel events it consumes and the preview consumes
/// them in the capture phase, so a listener on an enclosing element never
/// hears them. Capture listeners run in paint order, so this layer must be
/// the pane's first child to hear the wheel before the pane takes it.
///
/// ### Arguments
/// - `sync`: The split view's synchronization state
/// - `pane`: The pane this layer covers; its parent must be positioned, and
///   the layer must come before the pane's content
///
/// ### Returns
/// - `impl IntoElement`: An overlay that paints nothing and takes no input
pub(super) fn lead_tracker(sync: Entity<ScrollSync>, pane: Pane) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window, _| {
            let on_scroll = {
                let sync = sync.clone();
                move |event: &ScrollEvent, phase, _: &mut Window, cx: &mut App| {
                    if phase == DispatchPhase::Capture && bounds.contains(&event.position) {
                        take_lead(&sync, pane, cx);
                    }
                }
            };
            window.on_mouse_event(on_scroll);
            window.on_mouse_event(
                move |event: &MouseDownEvent, phase, _: &mut Window, cx: &mut App| {
                    if phase == DispatchPhase::Capture && bounds.contains(&event.position) {
                        take_lead(&sync, pane, cx);
                    }
                },
            );
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Hand the lead of linked panes to `pane` from the offset it has now, so
/// only its next movement moves the other pane; clicking does not.
///
/// ### Arguments
/// - `sync`: The split view's synchronization state
/// - `pane`: The pane the user is working in
/// - `cx`: The application context
pub(super) fn take_lead(sync: &Entity<ScrollSync>, pane: Pane, cx: &mut App) {
    let state = sync.read(cx);
    if !state.linked || state.driver == pane {
        return;
    }
    let offset = match pane {
        Pane::Editor => state.editor_extent(cx).map(|extent| extent.offset),
        Pane::Preview => Some(state.preview_extent(cx).offset),
    };
    sync.update(cx, |state, _| {
        state.driver = pane;
        state.driver_offset = offset;
    });
}
