//! The native PTY and child process owned by one local shell tab.
use super::{Command, ShellConnection, ShellEvent};
use async_channel::Receiver;
use futures::{
    SinkExt,
    channel::mpsc,
    executor::block_on,
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{io, path::Path, thread};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix::Terminal;
#[cfg(windows)]
use windows::Terminal;

impl ShellConnection {
    pub(crate) fn start_local(
        rows: u16,
        cols: u16,
        directory: Option<&Path>,
    ) -> anyhow::Result<Self> {
        let mut command = CommandBuilder::new_default_prog();
        command.env("TERM", "xterm-256color");
        // An enclosing terminal may have exported a fixed size. This PTY's
        // dimensions come from its grid and are updated as the tab resizes.
        command.env_remove("LINES");
        command.env_remove("COLUMNS");
        if let Some(directory) = directory {
            command.cwd(directory);
        }
        Self::start_local_command(command, pty_size(rows, cols))
    }

    fn start_local_command(command: CommandBuilder, size: PtySize) -> anyhow::Result<Self> {
        let pair = native_pty_system().openpty(size)?;
        let terminal = Terminal::new(pair.master)?;
        let child = RunningChild(pair.slave.spawn_command(command)?);
        drop(pair.slave);

        let (connection, incoming, mut output, closed) = Self::channels();
        thread::Builder::new()
            .name("local-shell".into())
            .spawn(move || {
                if let Some(result) = block_on(terminal.run(child, &incoming, &mut output, closed))
                {
                    let event = match result {
                        Ok(()) => ShellEvent::Exited,
                        Err(error) => ShellEvent::Failed(error.to_string()),
                    };
                    let _ = block_on(output.send(event));
                }
            })?;
        Ok(connection)
    }
}

struct RunningChild(Box<dyn Child + Send + Sync>);

impl Drop for RunningChild {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(Some(_))) {
            return;
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn pty_size(rows: u16, cols: u16) -> PtySize {
    #[cfg(windows)]
    let (rows, cols) = (
        rows.min(i16::MAX.unsigned_abs()),
        cols.min(i16::MAX.unsigned_abs()),
    );
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn is_pty_closed(error: &io::Error) -> bool {
    #[cfg(unix)]
    if error.raw_os_error() == Some(libc::EIO) {
        return true;
    }
    error.kind() == io::ErrorKind::BrokenPipe
}

async fn read_output(
    mut reader: impl AsyncRead + Unpin,
    output: &mut mpsc::Sender<ShellEvent>,
) -> anyhow::Result<()> {
    let mut buffer = vec![0; 16 * 1024];
    loop {
        match reader.read(&mut buffer).await {
            Ok(0) => return Ok(()),
            Ok(size) => {
                if output
                    .send(ShellEvent::Output(buffer[..size].to_vec()))
                    .await
                    .is_err()
                {
                    return Ok(());
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if is_pty_closed(&error) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
}

async fn write_input(
    mut writer: impl AsyncWrite + Unpin,
    master: &dyn MasterPty,
    incoming: &Receiver<Command>,
) -> anyhow::Result<()> {
    while let Ok(command) = incoming.recv().await {
        match command {
            Command::Input { bytes, .. } => {
                let result = async {
                    writer.write_all(&bytes).await?;
                    writer.flush().await
                };
                if let Err(error) = result.await {
                    if is_pty_closed(&error) {
                        break;
                    }
                    return Err(error.into());
                }
            }
            Command::Resize { rows, cols } => master.resize(pty_size(rows, cols))?,
        }
    }
    // The reader reports EOF after delivering the last output. A closed
    // input pipe can be observed first when the child exits.
    futures::future::pending().await
}

#[cfg(all(test, unix))]
mod tests;
