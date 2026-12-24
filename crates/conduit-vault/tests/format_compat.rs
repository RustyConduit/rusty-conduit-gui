//! Files written by released versions must keep opening.
//!
//! `tests/fixtures/` holds a vault and a key backup written by v1.1.3 (argon2 0.5,
//! chacha20poly1305 0.10). They hold made-up secrets. Never regenerate them to make a failing
//! test pass: a failure here means users could not open their own vaults. To add files written
//! by a later version, run the ignored test and give the new files new names.

use conduit_vault::{export_backup, generate_key, import_backup, import_key, Argon2Params, BackupKey, KeyGenAlgorithm, Vault, VaultError};
use std::path::{Path, PathBuf};

const PASSWORD: &[u8] = "correct horse \u{1f40e} battery".as_bytes();
const SECRETS: [(&str, &[u8]); 3] = [
    ("password", b"hunter2-not-real"),
    ("passphrase", "p\u{e4}ssphrase \u{2713}".as_bytes()),
    ("ca-passphrase", b""),
];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// Opens a copy, because unlocking and saving may rewrite the file.
fn vault_copy(tag: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("conduit-vault-compat-{}-{tag}", uuid::Uuid::new_v4()));
    std::fs::copy(fixture("vault-v1.1.3.bin"), &path).unwrap();
    path
}

fn read_ids() -> Vec<String> {
    std::fs::read_to_string(fixture("vault-v1.1.3.ids")).unwrap().lines().map(str::to_owned).collect()
}

#[test]
fn a_vault_from_v1_1_3_unlocks_and_reads() {
    let path = vault_copy("read");
    let mut vault = Vault::open_locked(&path).unwrap();
    vault.unlock_with_password(PASSWORD).unwrap();
    for (id, (_, secret)) in read_ids().iter().zip(SECRETS) {
        assert_eq!(&vault.get_secret(id).unwrap()[..], secret);
    }
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_vault_from_v1_1_3_can_be_changed_and_reopened() {
    let path = vault_copy("write");
    let mut vault = Vault::open_locked(&path).unwrap();
    vault.unlock_with_password(PASSWORD).unwrap();
    let added = vault.put_secret("password", b"added later").unwrap();
    drop(vault);

    let mut vault = Vault::open_locked(&path).unwrap();
    vault.unlock_with_password(PASSWORD).unwrap();
    assert_eq!(&vault.get_secret(&added).unwrap()[..], b"added later");
    assert_eq!(&vault.get_secret(&read_ids()[0]).unwrap()[..], SECRETS[0].1);
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_vault_from_v1_1_3_rejects_a_wrong_password() {
    let path = vault_copy("wrong");
    let mut vault = Vault::open_locked(&path).unwrap();
    assert!(matches!(vault.unlock_with_password(b"wrong"), Err(VaultError::UnlockFailed)));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn a_key_backup_from_v1_1_3_imports() {
    let bundle = std::fs::read(fixture("backup-v1.1.3.json")).unwrap();
    let keys = import_backup(&bundle, PASSWORD).unwrap();
    let expected = std::fs::read_to_string(fixture("backup-v1.1.3.names")).unwrap();
    assert_eq!(keys.len(), 2);
    for (key, name) in keys.iter().zip(expected.lines()) {
        assert_eq!(format!("{} {}", key.name, key.fingerprint_sha256), name);
        // The private key inside still parses and is the one that was backed up.
        let (_, info) = import_key(&key.private_key_openssh, None).unwrap();
        assert_eq!(info.fingerprint_sha256, key.fingerprint_sha256);
    }
    assert!(import_backup(&bundle, b"wrong").is_err());
}

#[test]
#[ignore = "writes new fixture files; see the module comment"]
fn write_fixtures() {
    let dir = PathBuf::from(std::env::var("CONDUIT_FIXTURE_OUT").expect("set CONDUIT_FIXTURE_OUT to a folder"));
    let path = dir.join("vault.bin");
    // The production cost, so the fixture covers what users really have.
    let mut vault = Vault::create_with_password(&path, PASSWORD, Argon2Params::BASELINE).unwrap();
    let ids: Vec<String> = SECRETS.iter().map(|(kind, secret)| vault.put_secret(kind, secret).unwrap()).collect();
    std::fs::write(dir.join("vault.ids"), ids.join("\n") + "\n").unwrap();

    let keys: Vec<BackupKey> = [("ed", KeyGenAlgorithm::Ed25519), ("ec", KeyGenAlgorithm::EcdsaP256)]
        .into_iter()
        .map(|(name, algorithm)| {
            let (key, info) = generate_key(algorithm).unwrap();
            BackupKey::from_key(name, &key, &info, "Generated", 1_700_000_000)
        })
        .collect();
    let names: String = keys.iter().map(|k| format!("{} {}\n", k.name, k.fingerprint_sha256)).collect();
    std::fs::write(dir.join("backup.names"), names).unwrap();
    std::fs::write(dir.join("backup.json"), export_backup(&keys, PASSWORD, Argon2Params::BASELINE).unwrap()).unwrap();
}
