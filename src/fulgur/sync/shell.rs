//! Transport shared by the local and SSH terminal sessions.
mod local;

use async_channel::{Receiver, Sender};
use futures::channel::{mpsc, oneshot};

pub(crate) enum ShellEvent {
    Output(Vec<u8>),
    Exited,
    Failed(String),
}

pub(crate) enum Command {
    Input { bytes: Vec<u8>, written: usize },
    Resize { rows: u16, cols: u16 },
}

pub(crate) struct ShellInput {
    commands: Sender<Command>,
    // Dropping the tab also interrupts a blocked write or a full output queue.
    _shutdown: oneshot::Sender<()>,
}

impl ShellInput {
    pub(crate) fn send(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            let _ = self.commands.try_send(Command::Input { bytes, written: 0 });
        }
    }

    pub(crate) fn resize(&self, rows: u16, cols: u16) {
        if rows > 0 && cols > 0 {
            let _ = self.commands.try_send(Command::Resize { rows, cols });
        }
    }
}

pub(crate) struct ShellConnection {
    pub(crate) input: ShellInput,
    pub(crate) events: mpsc::Receiver<ShellEvent>,
}

impl ShellConnection {
    pub(super) fn channels() -> (
        Self,
        Receiver<Command>,
        mpsc::Sender<ShellEvent>,
        oneshot::Receiver<()>,
    ) {
        let (commands, incoming) = async_channel::unbounded();
        // Back-pressure output if rendering cannot keep up with a verbose process.
        let (output, events) = mpsc::channel(16);
        let (shutdown, closed) = oneshot::channel();
        let input = ShellInput {
            commands,
            _shutdown: shutdown,
        };
        (Self { input, events }, incoming, output, closed)
    }

    #[cfg(all(test, feature = "gpui-test-support"))]
    pub(crate) fn fixture() -> (Self, mpsc::Sender<ShellEvent>, Receiver<Command>) {
        let (connection, incoming, output, _) = Self::channels();
        (connection, output, incoming)
    }
}
