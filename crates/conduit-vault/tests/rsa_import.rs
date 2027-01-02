//! RSA keys import from every format `ssh-keygen`, `openssl`, and PuTTY write.
//!
//! `tests/fixtures/rsa/` holds one throwaway key in each format, written by those tools.

use conduit_vault::{check_key_strength, generate_key, import_key, KeyGenAlgorithm, KeyInfo, VaultError};

const PASSPHRASE: &[u8] = b"test-pass";
const PLAIN: [&str; 4] = ["openssh", "pkcs1.pem", "pkcs8.pem", "key.ppk"];
const ENCRYPTED: [&str; 4] = [
    "openssh-encrypted",
    "pkcs1-encrypted.pem",
    "pkcs8-encrypted.pem",
    "key-encrypted.ppk",
];

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/rsa/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

/// `<algorithm> <base64>`, without the comment.
fn without_comment(public_key: &str) -> String {
    public_key.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
}

fn assert_is_the_test_key(name: &str, info: &KeyInfo) {
    assert_eq!(info.algorithm, "RSA", "{name}");
    assert_eq!(
        without_comment(&info.public_key_openssh),
        without_comment(&fixture("key.pub")),
        "{name}"
    );
}

fn reason(result: Result<(russh::keys::PrivateKey, KeyInfo), VaultError>) -> String {
    match result {
        Err(VaultError::Key { reason }) => reason,
        other => panic!("expected a key error, got {:?}", other.map(|(_, info)| info)),
    }
}

#[test]
fn short_rsa_keys_are_read_but_refused_as_new_keys() {
    // Reading still works, for keys already in the vault and in backups.
    let (weak, _) = import_key(&fixture("openssh-1024"), None).unwrap();
    let error = check_key_strength(&weak).unwrap_err().to_string();
    assert!(error.contains("1024 bits") && error.contains("2048"), "{error}");

    let (strong, _) = import_key(&fixture("openssh"), None).unwrap();
    check_key_strength(&strong).unwrap();
    for algorithm in [KeyGenAlgorithm::Ed25519, KeyGenAlgorithm::EcdsaP256] {
        check_key_strength(&generate_key(algorithm).unwrap().0).unwrap();
    }
}

#[test]
fn unencrypted_keys_import() {
    for name in PLAIN {
        let (key, info) = import_key(&fixture(name), None).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_is_the_test_key(name, &info);
        // A passphrase typed for a key that has none is ignored.
        import_key(&fixture(name), Some(PASSPHRASE)).unwrap_or_else(|e| panic!("{name}: {e}"));
        // The vault stores the key like this and imports it again to use it.
        let stored = key.to_openssh(russh::keys::ssh_key::LineEnding::LF).unwrap();
        assert_is_the_test_key(name, &import_key(&stored, None).unwrap().1);
    }
}

#[test]
fn encrypted_keys_import_with_their_passphrase_only() {
    for name in ENCRYPTED {
        let pem = fixture(name);
        let (key, info) = import_key(&pem, Some(PASSPHRASE)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_is_the_test_key(name, &info);
        assert!(!key.is_encrypted(), "{name}");
        assert_eq!(reason(import_key(&pem, Some(b"wrong"))), "wrong passphrase", "{name}");
        assert_eq!(reason(import_key(&pem, None)), "passphrase required for encrypted key", "{name}");
    }
}

#[test]
fn an_unsupported_cipher_says_what_to_do() {
    let pem = fixture("pkcs1-encrypted.pem").replace("AES-128-CBC", "DES-EDE3-CBC");
    let pkcs1 = reason(import_key(&pem, Some(PASSPHRASE)));
    assert!(pkcs1.contains("DES-EDE3-CBC") && pkcs1.contains("ssh-keygen -p"), "{pkcs1}");
    // Written by the `openssl` of macOS, which still uses MD5 and DES.
    let pkcs8 = reason(import_key(&fixture("pkcs8-encrypted-des.pem"), Some(PASSPHRASE)));
    assert!(pkcs8.contains("old cipher") && pkcs8.contains("ssh-keygen -p"), "{pkcs8}");
}

#[test]
fn broken_keys_are_errors() {
    for name in PLAIN.iter().chain(&ENCRYPTED) {
        let text = fixture(name);
        let half = &text[..text.len() / 2];
        assert!(import_key(half, Some(PASSPHRASE)).is_err(), "{name}");
    }
}
