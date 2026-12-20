use super::{CommandBuilder, ShellConnection, ShellEvent, pty_size};
use async_io::Timer;
use futures::{FutureExt, StreamExt, executor::block_on, future::Future};
use std::time::Duration;

fn with_deadline<T>(operation: impl Future<Output = T>) -> T {
    block_on(async {
        futures::select! {
            result = operation.fuse() => result,
            _ = FutureExt::fuse(Timer::after(Duration::from_secs(5))) => panic!("local PTY timed out"),
        }
    })
}

fn test_shell() -> ShellConnection {
    let mut command = CommandBuilder::new("/bin/sh");
    command.env_remove("ENV");
    ShellConnection::start_local_command(command, pty_size(24, 80))
        .expect("start a local fixture PTY")
}

#[test]
fn local_shell_uses_a_tty_accepts_input_and_reports_exit() {
    let ShellConnection { input, mut events } = test_shell();
    input.resize(31, 93);
    input.send(b"test -t 0 && test -t 1 && printf 'local-ready\\n' && stty size; exit\r".to_vec());

    let mut output = Vec::new();
    with_deadline(async {
        loop {
            match events.next().await {
                Some(ShellEvent::Output(bytes)) => output.extend(bytes),
                Some(ShellEvent::Exited) => break,
                Some(ShellEvent::Failed(error)) => panic!("{error}"),
                None => panic!("expected an exit event"),
            }
        }
    });
    let output = String::from_utf8_lossy(&output);
    assert!(output.contains("local-ready\r\n"), "{output}");
    assert!(output.contains("31 93"), "{output}");
}

#[test]
fn dropping_the_terminal_input_reaps_a_running_shell() {
    let ShellConnection { input, mut events } = test_shell();
    input.send(b"trap '' HUP; printf 'local-running\\n'; while :; do :; done\r".to_vec());
    with_deadline(async {
        let mut output = Vec::new();
        loop {
            match events.next().await {
                Some(ShellEvent::Output(bytes)) => {
                    output.extend(bytes);
                    if String::from_utf8_lossy(&output).contains("local-running\r\n") {
                        break;
                    }
                }
                _ => panic!("shell stopped before closing the tab"),
            }
        }
    });

    drop(input);
    with_deadline(async {
        while let Some(event) = events.next().await {
            assert!(matches!(event, ShellEvent::Output(_)));
        }
    });
}
