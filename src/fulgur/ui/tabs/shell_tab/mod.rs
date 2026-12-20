//! Interactive shell tab: a VT100 screen fed by one SSH or local PTY.
mod keys;
mod mouse_reporting;
mod palette;
mod render;
mod selection;
#[cfg(all(test, feature = "gpui-test-support"))]
mod tests;

use crate::fulgur::{
    i18n::tr,
    sync::ssh::shell::{ShellConnection, ShellEvent, ShellInput},
    ui::tabs::tab::TabId,
};
use futures::StreamExt;
use gpui_kit::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, InputPreference, Keystroke,
    Pixels, SharedString, Subscription, Task,
};
use keys::KeyInput;
use selection::Selection;
use std::time::Duration;

/// Rows and columns the remote PTY starts with, before the first layout.
pub(crate) const DEFAULT_ROWS: u16 = 24;
/// Columns the remote PTY starts with, before the first layout.
pub(crate) const DEFAULT_COLS: u16 = 80;
/// Output chunks applied per foreground turn while a verbose process streams.
const OUTPUT_BATCH: usize = 8;
/// Pause after a full batch so keys, closing and paints run between bursts.
const BUSY_YIELD: Duration = Duration::from_millis(8);

/// An open SSH or local shell in the tab bar.
pub struct ShellTab {
    pub id: TabId,
    pub title: SharedString,
    pub view: Entity<ShellView>,
    pub(in crate::fulgur) target: Option<ShellTarget>,
    pub(in crate::fulgur) reconnecting: bool,
}

/// Where the process behind a shell tab runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    /// A remote shell opened over SSH.
    Ssh,
    /// A shell started on this computer.
    Local,
}

impl ShellKind {
    /// Short name read by assistive technology and shown in the status bar.
    ///
    /// ### Returns
    /// - `&'static str`: The name in the UI language
    pub fn name(self) -> &'static str {
        match self {
            Self::Ssh => tr("SSH shell", "SSH 셸"),
            Self::Local => tr("Local shell", "로컬 셸"),
        }
    }

    /// Hover hint and accessible description of the shell's tab.
    ///
    /// ### Returns
    /// - `&'static str`: The hint in the UI language
    pub fn tab_hint(self) -> &'static str {
        match self {
            Self::Ssh => tr("Interactive SSH shell", "대화형 SSH 셸"),
            Self::Local => tr("Local shell", "로컬 셸"),
        }
    }

    /// Status bar state of a session that ended normally.
    fn ended_label(self) -> &'static str {
        match self {
            Self::Ssh => tr("SSH shell ended", "SSH 셸 종료됨"),
            Self::Local => tr("Local shell ended", "로컬 셸 종료됨"),
        }
    }

    /// Status bar state of a session that stopped with an error.
    fn failed_label(self) -> &'static str {
        match self {
            Self::Ssh => tr("SSH shell disconnected", "SSH 셸 연결 끊김"),
            Self::Local => tr("Local shell error", "로컬 셸 오류"),
        }
    }

    /// Message shown under the terminal when the session ended normally.
    fn ended_message(self) -> &'static str {
        match self {
            Self::Ssh => tr(
                "The shell session ended. Close this tab or open a new shell from Explorer.",
                "셸 세션이 종료되었습니다. 이 탭을 닫거나 탐색기에서 새 셸을 여세요.",
            ),
            Self::Local => tr(
                "The local shell ended. Close this tab or open a new shell.",
                "로컬 셸이 종료되었습니다. 이 탭을 닫거나 새 셸을 여세요.",
            ),
        }
    }

    /// Title of the dialog that confirms closing the shell's tab.
    ///
    /// ### Returns
    /// - `&'static str`: The title in the UI language
    pub(crate) fn close_title(self) -> &'static str {
        match self {
            Self::Ssh => tr("Close SSH shell?", "SSH 셸을 닫을까요?"),
            Self::Local => tr("Close local shell?", "로컬 셸을 닫을까요?"),
        }
    }

    /// Close confirmation text for a session that is still running.
    ///
    /// ### Returns
    /// - `&'static str`: The message in the UI language
    pub(crate) fn close_running_message(self) -> &'static str {
        match self {
            Self::Ssh => tr(
                "Closing this tab disconnects its SSH shell. Running commands may stop.",
                "이 탭을 닫으면 SSH 셸 연결이 끊어집니다. 실행 중인 명령이 중단될 수 있습니다.",
            ),
            Self::Local => tr(
                "Closing this tab stops its local shell. Running commands may stop.",
                "이 탭을 닫으면 로컬 셸이 종료됩니다. 실행 중인 명령이 중단될 수 있습니다.",
            ),
        }
    }

    /// Close confirmation text for a session that already ended.
    ///
    /// ### Returns
    /// - `&'static str`: The message in the UI language
    pub(crate) fn close_ended_message(self) -> &'static str {
        match self {
            Self::Ssh => tr(
                "This SSH session has ended. Closing the tab clears its terminal output.",
                "이미 종료된 SSH 세션입니다. 탭을 닫으면 터미널 출력이 사라집니다.",
            ),
            Self::Local => tr(
                "This local shell has ended. Closing the tab clears its terminal output.",
                "이미 종료된 로컬 셸입니다. 탭을 닫으면 터미널 출력이 사라집니다.",
            ),
        }
    }

    /// Message put before the error when the session stopped with an error.
    fn failed_message(self) -> &'static str {
        match self {
            Self::Ssh => tr("The SSH shell disconnected.", "SSH 셸 연결이 끊어졌습니다."),
            Self::Local => tr(
                "The local shell stopped with an error.",
                "로컬 셸이 오류로 중지되었습니다.",
            ),
        }
    }
}

/// The saved connection and resolved username used to open the shell.
pub(in crate::fulgur) struct ShellTarget {
    pub profile_id: String,
    pub user: String,
}

impl ShellTab {
    /// Wrap a connected SSH shell in a tab.
    ///
    /// ### Arguments
    /// - `id`: The tab identifier
    /// - `title`: The tab title
    /// - `session`: The connected PTY; the tab owns it until it closes
    /// - `scrollback_lines`: The number of terminal history lines to keep
    /// - `cx`: The application context
    ///
    /// ### Returns
    /// - `Self`: The shell tab
    pub(crate) fn new(
        id: TabId,
        title: SharedString,
        session: ShellConnection,
        scrollback_lines: usize,
        cx: &mut App,
    ) -> Self {
        Self::with_kind(id, title, session, ShellKind::Ssh, scrollback_lines, cx)
    }

    /// Wrap a shell running on this computer in a tab.
    ///
    /// The tab is labelled as a local shell and offers no SSH reconnect.
    ///
    /// ### Arguments
    /// - `id`: The tab identifier
    /// - `title`: The tab title
    /// - `session`: The connected local PTY; the tab owns it until it closes
    /// - `scrollback_lines`: The number of terminal history lines to keep
    /// - `cx`: The application context
    ///
    /// ### Returns
    /// - `Self`: The shell tab
    pub(crate) fn new_local(
        id: TabId,
        title: SharedString,
        session: ShellConnection,
        scrollback_lines: usize,
        cx: &mut App,
    ) -> Self {
        Self::with_kind(id, title, session, ShellKind::Local, scrollback_lines, cx)
    }

    fn with_kind(
        id: TabId,
        title: SharedString,
        session: ShellConnection,
        kind: ShellKind,
        scrollback_lines: usize,
        cx: &mut App,
    ) -> Self {
        let view = cx.new(|cx| ShellView::new(session, kind, scrollback_lines, cx));
        Self {
            id,
            title,
            view,
            target: None,
            reconnecting: false,
        }
    }

    /// Where this tab's shell runs.
    ///
    /// ### Arguments
    /// - `cx`: The application context
    ///
    /// ### Returns
    /// - `ShellKind`: SSH or local
    pub fn kind(&self, cx: &App) -> ShellKind {
        self.view.read(cx).kind()
    }
}

/// Answers to terminal status queries, queued while output is parsed.
#[derive(Default)]
struct Replies(Vec<u8>);

impl vt100::Callbacks for Replies {
    /// Answer device status reports (`CSI 5 n`, `CSI 6 n`, `CSI ? 6 n`).
    ///
    /// Line editors such as `prompt_toolkit` wait for the cursor report. Only
    /// the status and the 1-based cursor position are disclosed.
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if c != 'n' || i2.is_some() {
            return;
        }
        let private = match i1 {
            None => false,
            Some(b'?') => true,
            Some(_) => return,
        };
        match (private, params.first().and_then(|param| param.first())) {
            (false, Some(5)) => self.0.extend_from_slice(b"\x1b[0n"),
            (_, Some(6)) => {
                let (row, col) = screen.cursor_position();
                let marker = if private { "?" } else { "" };
                let report = format!(
                    "\x1b[{marker}{};{}R",
                    u32::from(row) + 1,
                    u32::from(col) + 1
                );
                self.0.extend_from_slice(report.as_bytes());
            }
            _ => {}
        }
    }
}

/// Lifecycle of the remote process shown in a shell tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellState {
    Running,
    Exited,
    Failed(SharedString),
}

/// Terminal screen and keyboard input of one shell tab.
pub struct ShellView {
    parser: vt100::Parser<Replies>,
    input: ShellInput,
    focus: FocusHandle,
    kind: ShellKind,
    state: ShellState,
    /// Text the IME is composing, shown at the cursor until committed.
    marked: Option<String>,
    /// Fraction of a line left over from precise scrolling.
    scroll_remainder: f32,
    grid_bounds: Option<Bounds<Pixels>>,
    selection: Option<Selection>,
    /// Cells where the left, middle, and right buttons started a remote click.
    mouse_presses: [Option<(u16, u16)>; 3],
    events: Task<()>,
    _keys: Subscription,
}

impl ShellView {
    fn new(
        session: ShellConnection,
        kind: ShellKind,
        scrollback_lines: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        let ShellConnection { input, events } = session;
        let events = Self::listen(events, cx);
        let weak = cx.weak_entity();
        // Interceptors run before key bindings, so Control chords reach the PTY.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let Some(view) = weak.upgrade() else {
                return;
            };
            if !view.read(cx).focus.is_focused(window) {
                return;
            }
            if event.input_preference == InputPreference::CharacterInput
                && event.keystroke.key_char.is_some()
            {
                return;
            }
            if view.update(cx, |view, cx| view.handle_keystroke(&event.keystroke, cx)) {
                cx.stop_propagation();
            }
        });
        Self {
            parser: vt100::Parser::new_with_callbacks(
                DEFAULT_ROWS,
                DEFAULT_COLS,
                scrollback_lines,
                Replies::default(),
            ),
            input,
            focus: cx.focus_handle(),
            kind,
            state: ShellState::Running,
            marked: None,
            scroll_remainder: 0.,
            grid_bounds: None,
            selection: None,
            mouse_presses: [None; 3],
            events,
            _keys: keys,
        }
    }

    fn listen(
        events: futures::channel::mpsc::Receiver<ShellEvent>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        // The task holds only a weak handle, so it cannot keep the SSH session alive.
        cx.spawn(async move |this, cx| {
            let mut events = events.ready_chunks(OUTPUT_BATCH);
            while let Some(batch) = events.next().await {
                // A stream that is always ready never suspends on its own.
                let busy = batch.len() == OUTPUT_BATCH;
                let Ok(running) = this.update(cx, |view, cx| view.apply(batch, cx)) else {
                    return;
                };
                if !running {
                    return;
                }
                if busy {
                    cx.background_executor().timer(BUSY_YIELD).await;
                }
            }
            let _ = this.update(cx, |view, cx| view.apply(vec![ShellEvent::Exited], cx));
        })
    }

    pub(in crate::fulgur) fn replace_connection(
        &mut self,
        session: ShellConnection,
        scrollback_lines: usize,
        cx: &mut Context<Self>,
    ) {
        let ShellConnection { input, events } = session;
        let (rows, cols) = self.size();
        if (rows, cols) != (DEFAULT_ROWS, DEFAULT_COLS) {
            input.resize(rows, cols);
        }
        self.events = Self::listen(events, cx);
        self.input = input;
        self.parser =
            vt100::Parser::new_with_callbacks(rows, cols, scrollback_lines, Replies::default());
        self.state = ShellState::Running;
        self.marked = None;
        self.scroll_remainder = 0.;
        self.selection = None;
        self.mouse_presses.fill(None);
        cx.notify();
    }

    /// Apply a batch of remote events and repaint once.
    ///
    /// ### Returns
    /// - `bool`: Whether the session is still running
    fn apply(&mut self, batch: Vec<ShellEvent>, cx: &mut Context<Self>) -> bool {
        let alternate = self.parser.screen().alternate_screen();
        for event in batch {
            if self.state != ShellState::Running {
                break;
            }
            match event {
                ShellEvent::Output(bytes) => {
                    self.parser.process(&bytes);
                    if !mouse_reporting::reports_release(self.parser.screen().mouse_protocol_mode())
                    {
                        self.mouse_presses.fill(None);
                    }
                    let replies = std::mem::take(&mut self.parser.callbacks_mut().0);
                    // Replies go straight back without leaving the scrollback view.
                    self.write_pty(replies);
                }
                ShellEvent::Exited => self.state = ShellState::Exited,
                ShellEvent::Failed(message) => self.state = ShellState::Failed(message.into()),
            }
        }
        // A prompt update on another row leaves the selection intact. A redraw
        // that replaces the selected text must not silently change what Copy takes.
        if self.selection.as_ref().is_some_and(|s| {
            alternate != self.parser.screen().alternate_screen() || !s.matches(self.parser.screen())
        }) {
            self.selection = None;
        }
        cx.notify();
        self.state == ShellState::Running
    }

    /// The remote process state.
    pub fn state(&self) -> &ShellState {
        &self.state
    }

    /// Where the shell process runs.
    pub fn kind(&self) -> ShellKind {
        self.kind
    }

    /// The current PTY size as `(rows, cols)`.
    pub fn size(&self) -> (u16, u16) {
        self.parser.screen().size()
    }

    /// One-line description for the status bar.
    pub fn status_label(&self) -> String {
        let (rows, cols) = self.size();
        let state = match self.state {
            ShellState::Running => self.kind.name(),
            ShellState::Exited => self.kind.ended_label(),
            ShellState::Failed(_) => self.kind.failed_label(),
        };
        format!("{state} · {cols}×{rows}")
    }

    /// The visible screen as plain text, one line per row.
    pub fn screen_text(&self) -> String {
        self.parser.screen().contents()
    }

    /// Send user input, returning to the live screen as other terminals do.
    fn send(&mut self, bytes: Vec<u8>) {
        if self.state != ShellState::Running || bytes.is_empty() {
            return;
        }
        self.parser.screen_mut().set_scrollback(0);
        self.selection = None;
        self.write_pty(bytes);
    }

    fn write_pty(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        self.input.send(bytes);
    }

    fn handle_keystroke(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        if self.marked.is_some() {
            // The IME owns keys while it composes.
            return false;
        }
        let app_cursor = self.parser.screen().application_cursor();
        match keys::key_input(keystroke, app_cursor, cfg!(target_os = "macos")) {
            KeyInput::Copy => {
                self.copy_selection(cx);
                true
            }
            KeyInput::Bytes(bytes) => {
                self.send(bytes);
                cx.notify();
                true
            }
            KeyInput::Paste => {
                self.paste(cx);
                true
            }
            KeyInput::Pass => false,
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let bracketed = self.parser.screen().bracketed_paste();
        self.send(keys::paste_bytes(&text, bracketed));
        cx.notify();
    }

    /// Text committed by the platform input, including IME results.
    fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.marked = None;
        self.send(keys::text_bytes(text));
        cx.notify();
    }

    /// Follow the laid-out viewport; the remote program redraws on resize.
    ///
    /// ### Returns
    /// - `bool`: Whether the size changed
    fn resize_to(&mut self, rows: u16, cols: u16) -> bool {
        if rows == 0 || cols == 0 || self.size() == (rows, cols) {
            return false;
        }
        self.parser.screen_mut().set_size(rows, cols);
        self.selection = None;
        self.input.resize(rows, cols);
        true
    }

    /// Scroll the history; positive values move back in time.
    fn scroll_lines(&mut self, lines: i32, cx: &mut Context<Self>) {
        let screen = self.parser.screen_mut();
        if screen.alternate_screen() || lines == 0 {
            return;
        }
        let current = screen.scrollback();
        let target = current.saturating_add_signed(lines as isize);
        screen.set_scrollback(target);
        if current != screen.scrollback() {
            self.selection = None;
        }
        cx.notify();
    }
}

impl Focusable for ShellView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
