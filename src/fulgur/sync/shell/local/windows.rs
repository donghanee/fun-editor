use super::{Command, MasterPty, RunningChild, ShellEvent, read_output, write_input};
use async_channel::Receiver;
use async_io::Timer;
use blocking::{Unblock, unblock};
use futures::{
    FutureExt,
    channel::{mpsc, oneshot},
};
use std::{io, time::Duration};

pub(super) struct Terminal {
    master: Box<dyn MasterPty + Send>,
    reader: Unblock<Box<dyn io::Read + Send>>,
    writer: Unblock<Box<dyn io::Write + Send>>,
}

impl Terminal {
    pub(super) fn new(master: Box<dyn MasterPty + Send>) -> anyhow::Result<Self> {
        let reader = Unblock::with_capacity(16 * 1024, master.try_clone_reader()?);
        let writer = Unblock::with_capacity(16 * 1024, master.take_writer()?);
        Ok(Self {
            master,
            reader,
            writer,
        })
    }

    pub(super) async fn run(
        self,
        mut child: RunningChild,
        incoming: &Receiver<Command>,
        output: &mut mpsc::Sender<ShellEvent>,
        closed: oneshot::Receiver<()>,
    ) -> Option<anyhow::Result<()>> {
        let Self {
            master,
            mut reader,
            writer,
        } = self;
        let (result, child_exited) = futures::select_biased! {
            _ = closed.fuse() => (None, false),
            result = read_output(&mut reader, output).fuse() => (Some(result), false),
            result = write_input(writer, master.as_ref(), incoming).fuse() => (Some(result), false),
            result = wait_for_exit(&mut child).fuse() => (Some(result), true),
        };
        drop(child);

        // ConPTY only closes its output pipe when the console handle closes.
        // Closing can write a final frame, so drain the pipe concurrently.
        let close = unblock(move || drop(master));
        let drain = async {
            let result = if child_exited {
                read_output(&mut reader, output).await
            } else {
                Ok(())
            };
            let _ = futures::io::copy(&mut reader, &mut futures::io::sink()).await;
            result
        };
        let ((), drain_result) = futures::future::join(close, drain).await;
        result.map(|result| result.and(drain_result))
    }
}

async fn wait_for_exit(child: &mut RunningChild) -> anyhow::Result<()> {
    while child.0.try_wait()?.is_none() {
        Timer::after(Duration::from_millis(100)).await;
    }
    Ok(())
}
