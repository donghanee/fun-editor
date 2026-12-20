use super::{Command, MasterPty, RunningChild, ShellEvent, read_output, write_input};
use async_channel::Receiver;
use async_io::Async;
use futures::{
    FutureExt,
    channel::{mpsc, oneshot},
};
use std::{fs::File, os::fd::BorrowedFd};

pub(super) struct Terminal {
    master: Box<dyn MasterPty + Send>,
    io: Async<File>,
}

impl Terminal {
    #[allow(
        unsafe_code,
        reason = "the PTY master remains owned while its descriptor is duplicated"
    )]
    pub(super) fn new(master: Box<dyn MasterPty + Send>) -> anyhow::Result<Self> {
        let fd = master
            .as_raw_fd()
            .ok_or_else(|| anyhow::anyhow!("native PTY has no file descriptor"))?;
        let owned = unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned()?;
        let io = Async::new(File::from(owned))?;
        Ok(Self { master, io })
    }

    pub(super) async fn run(
        self,
        child: RunningChild,
        incoming: &Receiver<Command>,
        output: &mut mpsc::Sender<ShellEvent>,
        closed: oneshot::Receiver<()>,
    ) -> Option<anyhow::Result<()>> {
        let result = futures::select_biased! {
            _ = closed.fuse() => None,
            result = read_output(&self.io, output).fuse() => Some(result),
            result = write_input(&self.io, self.master.as_ref(), incoming).fuse() => Some(result),
        };
        // Closing both masters hangs up the foreground job as well as the shell.
        drop(self);
        drop(child);
        result
    }
}
