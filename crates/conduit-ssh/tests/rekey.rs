//! A re-key must keep a Tunnel up, unless the server's host key is not the pinned one any more.

// Each test binary uses only part of the shared harness.
#[allow(dead_code)]
mod common;

use std::time::Duration;

use common::*;
use conduit_core::{HostKeyLookup, HostKeyRecord, Timestamp};
use conduit_ssh::{connect_chain, SshChain};
use russh::keys::HashAlg;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::time::timeout;

/// Sends `len` bytes through a new channel to an echo server and checks what comes back.
async fn echo_through(chain: &SshChain, echo: u16, len: usize) {
    let channel = chain.open_direct_tcpip("127.0.0.1", echo).await.unwrap();
    let (mut read, mut write) = tokio::io::split(channel.into_stream());
    let sent = payload(len);
    let expected = sent.clone();
    let writer = tokio::spawn(async move {
        write.write_all(&sent).await.unwrap();
        write.shutdown().await.unwrap();
    });
    let mut received = Vec::new();
    timeout(Duration::from_secs(20), read.read_to_end(&mut received))
        .await
        .expect("echo stalled")
        .unwrap();
    writer.await.unwrap();
    assert!(received == expected, "echoed bytes differ");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rekey_with_the_same_host_key_keeps_the_chain_up() {
    let nodes = [spawn_node(None).await, spawn_node(None).await];
    let specs = [
        spec(0, &nodes[0], vec![password_auth(PASSWORD)]),
        spec(1, &nodes[1], vec![password_auth(PASSWORD)]),
    ];
    let verifier = pin_all(&[&nodes[0], &nodes[1]]);
    let (tx, mut disconnects) = mpsc::unbounded_channel();
    let chain = connect_chain(&specs, &verifier, &options(), Some(tx))
        .await
        .unwrap();
    let echo = spawn_echo().await;

    for _ in 0..3 {
        chain.hop(0).unwrap().rekey_soon().await.unwrap();
        chain.hop(1).unwrap().rekey_soon().await.unwrap();
        echo_through(&chain, echo, 1024 * 1024).await;
    }

    assert!(!chain.is_closed());
    assert!(disconnects.try_recv().is_err(), "no hop may disconnect");
    chain.disconnect().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rekey_is_refused_once_the_host_key_is_not_the_pinned_one() {
    let node = spawn_node(None).await;
    let verifier = pin_all(&[&node]);
    let (tx, mut disconnects) = mpsc::unbounded_channel();
    let specs = [spec(0, &node, vec![password_auth(PASSWORD)])];
    let chain = connect_chain(&specs, &verifier, &options(), Some(tx))
        .await
        .unwrap();

    // The in-process server cannot swap its host key, so the pin moves to another key instead:
    // the re-key then presents a key other than the pinned one.
    let other = new_user_key().public_key().clone();
    verifier.store().write().unwrap().insert(
        HostKeyLookup {
            hop_id: "hop-0".into(),
            host: "127.0.0.1".into(),
            port: node.port,
        },
        HostKeyRecord {
            algorithm: other.algorithm().as_str().to_string(),
            fingerprint_sha256: other.fingerprint(HashAlg::Sha256).to_string(),
            public_key_openssh: None,
            first_seen: Timestamp(2),
            approved: true,
        },
    );
    chain.hop(0).unwrap().rekey_soon().await.unwrap();

    let event = timeout(Duration::from_secs(10), disconnects.recv())
        .await
        .expect("the re-key must end the session")
        .unwrap();
    let presented = node.host_key.fingerprint(HashAlg::Sha256).to_string();
    assert!(event.detail.contains(&presented), "{}", event.detail);
    assert!(chain.is_closed());
}
