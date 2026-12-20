//! An interactive PTY owns its SSH transport for the lifetime of one tab.
pub(crate) use super::super::shell::{Command, ShellConnection, ShellEvent, ShellInput};
use super::{error::SshError, session::SshTransport};
use async_channel::Receiver;
use async_io::{Async, Timer};
use futures::{FutureExt, SinkExt, channel::mpsc, executor::block_on, future};
use ssh2::{BlockDirections, Channel, ExtendedData, Session};
use std::{
    io::{self, Read, Write},
    net::TcpStream,
    thread,
    time::{Duration, Instant},
};

impl ShellConnection {
    pub(crate) fn start(
        SshTransport { session, socket }: SshTransport,
        keepalive_interval_secs: u32,
    ) -> Result<Self, SshError> {
        let open = || -> Result<Channel, ssh2::Error> {
            let mut channel = session.channel_session()?;
            channel.handle_extended_data(ExtendedData::Merge)?;
            channel.request_pty("xterm-256color", None, Some((80, 24, 0, 0)))?;
            channel.shell()?;
            Ok(channel)
        };
        let mut channel = open().map_err(|error| SshError::ConnectionFailed(error.to_string()))?;
        // No reply is needed to keep the path active. libssh2 does not expose
        // tracking for replies to these requests.
        session.set_keepalive(false, keepalive_interval_secs);
        let keepalive_interval = (keepalive_interval_secs > 0)
            .then(|| Duration::from_secs(u64::from(keepalive_interval_secs)));
        session.set_blocking(false);
        let socket =
            Async::new_nonblocking(socket).map_err(|e| SshError::IoError(e.to_string()))?;
        let (connection, incoming, mut output, closed) = Self::channels();
        thread::Builder::new()
            .name("ssh-shell".into())
            .spawn(move || {
                let result = block_on(async {
                    futures::select_biased! {
                        _ = closed.fuse() => Ok(()),
                        result = pump(&session, &socket, &mut channel, &incoming, &mut output, keepalive_interval).fuse() => result,
                    }
                });
                drop(socket);
                // libssh2 shutdown can wait on a vanished peer. Only this thread owns it.
                session.set_timeout(1000);
                session.set_blocking(true);
                let _ = channel.close();
                drop(channel);
                drop(session);
                let event = match result {
                    Ok(()) => ShellEvent::Exited,
                    Err(error) => ShellEvent::Failed(error.to_string()),
                };
                let _ = block_on(output.send(event));
            })
            .map_err(|error| SshError::IoError(error.to_string()))?;
        Ok(connection)
    }
}

impl Command {
    /// A nonblocking channel can accept only part of a paste, or defer a resize.
    fn apply(&mut self, channel: &mut Channel) -> io::Result<bool> {
        match self {
            Self::Input { bytes, written } => {
                let n = channel.write(&bytes[*written..])?;
                if n == 0 {
                    // libssh2 can report zero until the peer expands its channel window.
                    return Err(io::ErrorKind::WouldBlock.into());
                }
                *written += n;
                Ok(*written == bytes.len())
            }
            Self::Resize { rows, cols } => {
                channel.request_pty_size(u32::from(*cols), u32::from(*rows), None, None)?;
                Ok(true)
            }
        }
    }
}

/// Readiness for both directions is shared by all libssh2 operations on the session.
/// Capture the outbound flag immediately after each would-block result.
fn needs_writable_socket(session: &Session) -> bool {
    matches!(
        session.block_directions(),
        BlockDirections::Outbound | BlockDirections::Both
    )
}

async fn socket_ready(socket: &Async<TcpStream>, writable: bool) -> io::Result<()> {
    if writable {
        futures::select! {
            ready = socket.readable().fuse() => ready,
            ready = socket.writable().fuse() => ready,
        }
    } else {
        socket.readable().await
    }
}

async fn pump(
    session: &Session,
    socket: &Async<TcpStream>,
    channel: &mut Channel,
    incoming: &Receiver<Command>,
    output: &mut mpsc::Sender<ShellEvent>,
    keepalive_interval: Option<Duration>,
) -> io::Result<()> {
    let mut buffer = [0; 16 * 1024];
    let mut pending = None;
    let mut next_keepalive = keepalive_interval.map(|interval| Instant::now() + interval);
    while !incoming.is_closed() {
        if pending.is_none() {
            pending = incoming.try_recv().ok();
        }
        let mut progressed = false;
        let mut writable = false;
        let mut waiting_for_window = false;
        if let Some(command) = &mut pending {
            match command.apply(channel) {
                Ok(complete) => {
                    progressed = true;
                    if complete {
                        pending = None;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    writable = needs_writable_socket(session);
                    waiting_for_window = matches!(command, Command::Input { .. })
                        && channel.write_window().remaining == 0;
                }
                Err(e) => return Err(e),
            }
        }
        match channel.read(&mut buffer) {
            Ok(0) if channel.eof() => break,
            Ok(0) => {}
            Ok(n) => {
                next_keepalive = keepalive_interval.map(|interval| Instant::now() + interval);
                if output
                    .send(ShellEvent::Output(buffer[..n].to_vec()))
                    .await
                    .is_err()
                {
                    break;
                }
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                writable |= needs_writable_socket(session);
            }
            Err(e) => return Err(e),
        }
        // Reading may have consumed a window adjustment without producing any PTY bytes.
        if progressed {
            next_keepalive = keepalive_interval.map(|interval| Instant::now() + interval);
        }
        if progressed || (waiting_for_window && channel.write_window().remaining > 0) {
            continue;
        }

        let can_receive = pending.is_none();
        let receive = async {
            if can_receive {
                incoming.recv().await
            } else {
                future::pending().await
            }
        };
        let timer = next_keepalive.map_or_else(Timer::never, Timer::at);
        futures::select_biased! {
            command = receive.fuse() => match command {
                Ok(command) => pending = Some(command),
                Err(_) => break,
            },
            result = socket_ready(socket, writable).fuse() => result?,
            _ = timer.fuse() => {
                // A blocked SSH write owns the pending transport packet.
                // Let the original operation finish before sending a probe.
                if !writable {
                    session.keepalive_send()?;
                }
                next_keepalive = keepalive_interval.map(|interval| Instant::now() + interval);
            },
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::channel::mpsc::TryRecvError;
    use std::{
        path::Path,
        time::{Duration, Instant},
    };

    fn drain(connection: &mut mpsc::Receiver<ShellEvent>, expected: Option<&str>) {
        let limit = Instant::now() + Duration::from_secs(8);
        let mut bytes = Vec::new();
        loop {
            assert!(Instant::now() < limit, "timed out waiting for {expected:?}");
            match connection.try_recv() {
                Ok(ShellEvent::Output(data)) => {
                    bytes.extend(data);
                    if expected.is_some_and(|s| String::from_utf8_lossy(&bytes).contains(s)) {
                        return;
                    }
                }
                Ok(ShellEvent::Exited) => {
                    assert!(expected.is_none(), "shell exited before {expected:?}");
                    return;
                }
                Ok(ShellEvent::Failed(error)) => panic!("shell failed: {error}"),
                Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(5)),
                Err(TryRecvError::Closed) => panic!("missing shell exit event"),
            }
        }
    }

    fn connect() -> ShellConnection {
        let fixture = std::env::var_os("FUNIZ_SFTP_FIXTURE").unwrap();
        let (session, socket) =
            crate::test_support::ssh_session::connect_with_socket(Path::new(&fixture), 1, "key");
        ShellConnection::start(SshTransport { session, socket }, 30).unwrap()
    }

    fn connect_through_idle_relay(
        interval_secs: u32,
    ) -> (ShellConnection, std::sync::mpsc::Receiver<io::Result<u64>>) {
        use std::net::{Shutdown, TcpListener};

        let fixture = std::env::var_os("FUNIZ_SFTP_FIXTURE").unwrap();
        let root = Path::new(&fixture);
        let port = std::fs::read_to_string(root.join("port1")).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let relay_address = listener.local_addr().unwrap();
        let (closed, relay_result) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let (mut downstream, _) = listener.accept().unwrap();
            let mut upstream = TcpStream::connect(format!("127.0.0.1:{}", port.trim())).unwrap();
            let mut remote_reader = upstream.try_clone().unwrap();
            let mut local_writer = downstream.try_clone().unwrap();
            let server_to_client =
                thread::spawn(move || io::copy(&mut remote_reader, &mut local_writer));
            // Model a network path that drops a connection after eight seconds
            // without client traffic, even if the remote shell is still running.
            downstream
                .set_read_timeout(Some(Duration::from_secs(8)))
                .unwrap();
            let result = io::copy(&mut downstream, &mut upstream);
            let _ = downstream.shutdown(Shutdown::Both);
            let _ = upstream.shutdown(Shutdown::Both);
            let _ = server_to_client.join();
            let _ = closed.send(result);
        });
        let socket = TcpStream::connect(relay_address).unwrap();
        let session = crate::test_support::ssh_session::authenticate(root, 1, "key", &socket);
        let shell =
            ShellConnection::start(SshTransport { session, socket }, interval_secs).unwrap();
        (shell, relay_result)
    }

    #[test]
    #[ignore = "run scripts/test-sftp.sh for a disposable loopback server"]
    fn keepalive_survives_idle_network_timeout_over_disposable_ssh() {
        let (mut kept_alive, relay) = connect_through_idle_relay(5);
        let (disabled, idle_relay) = connect_through_idle_relay(0);
        let idle_error = idle_relay
            .recv_timeout(Duration::from_secs(12))
            .unwrap()
            .unwrap_err();
        assert!(matches!(
            idle_error.kind(),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
        ));
        drop(disabled);

        kept_alive
            .input
            .send(b"printf '%s%s\\n' shell alive\r".to_vec());
        drain(&mut kept_alive.events, Some("shellalive"));
        drop(kept_alive.input);
        drain(&mut kept_alive.events, None);
        assert!(relay.recv_timeout(Duration::from_secs(3)).is_ok());
    }

    #[test]
    #[ignore = "run scripts/test-sftp.sh for disposable loopback servers"]
    fn interactive_shells_over_disposable_ssh() {
        let mut first = connect();
        let mut second = connect();
        first.input.resize(35, 96);
        first.input.send(b"stty size\r".to_vec());
        drain(&mut first.events, Some("35 96"));
        second.input.send(b"stty size\r".to_vec());
        drain(&mut second.events, Some("24 80"));

        drop(first.input);
        drain(&mut first.events, None);
        second
            .input
            .send(b"printf '%s%s\\n' ready now; sleep 20\r".to_vec());
        drain(&mut second.events, Some("readynow"));
        second.input.send(vec![3]);
        second
            .input
            .send(b"printf '%s%s\\n' shell alive\r".to_vec());
        drain(&mut second.events, Some("shellalive"));
        second.input.send(b"exit\r".to_vec());
        drain(&mut second.events, None);
    }

    #[test]
    #[ignore = "run scripts/test-sftp.sh for disposable loopback servers"]
    fn queued_paste_and_delayed_output_over_disposable_ssh() {
        use sha2::{Digest, Sha256};

        let mut shell = connect();
        // Exceed the SSH channel window and leave many small writes behind the paste.
        let paste = vec![b'x'; 3 * 1024 * 1024];
        let tail = b"abcdefghijklmnopqrstuvwxyz";
        let digest = hex::encode(
            Sha256::new()
                .chain_update(&paste)
                .chain_update(tail)
                .finalize(),
        );
        let command = format!(
            "stty raw -echo; printf '%s%s' paste ready; sleep 0.2; digest=$(head -c {} | sha256sum); sleep 0.1; printf '%s' \"$digest\"; exit\r",
            paste.len() + tail.len()
        );
        shell.input.send(command.into_bytes());
        drain(&mut shell.events, Some("pasteready"));
        shell.input.send(paste);
        for &byte in tail {
            shell.input.send(vec![byte]);
        }
        drain(&mut shell.events, Some(&digest));
        drain(&mut shell.events, None);
    }

    #[test]
    #[ignore = "run scripts/test-sftp.sh for disposable loopback servers"]
    fn closing_a_shell_with_a_blocked_paste_over_disposable_ssh() {
        let mut shell = connect();
        shell
            .input
            .send(b"stty raw -echo; printf '%s%s' no reader; exec sleep 30\r".to_vec());
        drain(&mut shell.events, Some("noreader"));
        shell.input.send(vec![b'x'; 4 * 1024 * 1024]);
        // Give the peer's PTY and SSH window time to fill without a reader.
        thread::sleep(Duration::from_millis(150));
        drop(shell.input);
        drain(&mut shell.events, None);
    }
}
