use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{fs, net::TcpStream, path::Path};

pub fn connect(root: &Path, host: usize, method: &str) -> ssh2::Session {
    connect_with_socket(root, host, method).0
}

pub fn connect_with_socket(root: &Path, host: usize, method: &str) -> (ssh2::Session, TcpStream) {
    let port = fs::read_to_string(root.join(format!("port{host}"))).unwrap();
    let socket = TcpStream::connect(format!("127.0.0.1:{}", port.trim())).unwrap();
    let ssh = authenticate(root, host, method, &socket);
    (ssh, socket)
}

pub fn authenticate(root: &Path, host: usize, method: &str, socket: &TcpStream) -> ssh2::Session {
    let mut ssh = ssh2::Session::new().unwrap();
    ssh.set_tcp_stream(socket.try_clone().unwrap());
    ssh.set_timeout(5000);
    ssh.handshake().unwrap();
    let key = fs::read_to_string(root.join(format!("host{host}.pub"))).unwrap();
    let bytes = STANDARD
        .decode(key.split_whitespace().nth(1).unwrap())
        .unwrap();
    assert_eq!(
        ssh.host_key_hash(ssh2::HashType::Sha256).unwrap(),
        Sha256::digest(&bytes).as_slice()
    );
    match method {
        "agent" => ssh.userauth_agent("tester").unwrap(),
        "password" => ssh
            .userauth_password(
                "tester",
                fs::read_to_string(root.join("password")).unwrap().trim(),
            )
            .unwrap(),
        _ => ssh
            .userauth_pubkey_file("tester", None, &root.join("id"), None)
            .unwrap(),
    }
    ssh
}
