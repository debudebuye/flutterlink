use std::fs;
use std::path::Path;

use flutterlink_adb::{Adb, AdbError, PairingCode};
use flutterlink_config::Store;
use flutterlink_devices::{WirelessError, connect, disconnect, find_pairing_endpoint, pair};
use tempfile::TempDir;

const CONNECT: &str = "adb-PHONE-x1\t_adb-tls-connect._tcp\t10.0.0.2:4001\n";
const PAIRING: &str = "adb-PHONE-x1\t_adb-tls-pairing._tcp\t10.0.0.2:3001\n";

struct Phone {
    dir: TempDir,
    adb: Adb,
    store: Store,
}

impl Phone {
    fn new(services: &str, reachable: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir
            .path()
            .join(format!("adb{}", std::env::consts::EXE_SUFFIX));
        install(Path::new(env!("CARGO_BIN_EXE_fake_adb")), &exe);
        let phone = Self {
            adb: Adb::new(exe),
            store: Store::at(dir.path().join("config")),
            dir,
        };
        phone.set("services", services);
        phone.set("reachable", reachable);
        phone
    }

    fn set(&self, name: &str, text: &str) {
        fs::write(self.dir.path().join(name), text).unwrap();
    }

    fn log(&self) -> String {
        fs::read_to_string(self.dir.path().join("log")).unwrap_or_default()
    }
}

/// Linux refuses to start a file that any process still has open for writing. A
/// parallel test can briefly inherit the handle of a fresh copy, so link instead.
#[cfg(unix)]
fn install(from: &Path, to: &Path) {
    std::os::unix::fs::symlink(from, to).unwrap();
}

#[cfg(windows)]
fn install(from: &Path, to: &Path) {
    fs::copy(from, to).unwrap();
}

fn code(text: &str) -> PairingCode {
    text.parse().unwrap()
}

#[tokio::test]
async fn pairs_connects_and_remembers_without_storing_the_code() {
    let phone = Phone::new(&format!("{PAIRING}{CONNECT}"), "10.0.0.2:4001");
    let endpoint = find_pairing_endpoint(&phone.adb).await.unwrap();
    assert_eq!(endpoint.to_string(), "10.0.0.2:3001");

    let paired = pair(&phone.adb, &phone.store, &endpoint, &code("123456"))
        .await
        .unwrap();
    let device = paired.device.unwrap();
    assert_eq!(device.serial, "10.0.0.2:4001");
    assert_eq!(device.android_version.as_deref(), Some("14"));

    let saved = phone.store.load_devices().unwrap();
    assert_eq!(saved[0].id.as_deref(), Some("adb-PHONE-x1"));
    assert_eq!(saved[0].address, "10.0.0.2:4001");
    let file = fs::read_to_string(phone.dir.path().join("config/devices.json")).unwrap();
    assert!(!file.contains("123456"));
}

#[tokio::test]
async fn does_not_connect_twice_when_adb_connects_by_itself() {
    let phone = Phone::new(&format!("{PAIRING}{CONNECT}"), "10.0.0.2:4001");
    phone.set("auto_connect", "adb-PHONE-x1._adb-tls-connect._tcp");
    let endpoint = "10.0.0.2:3001".parse().unwrap();
    let paired = pair(&phone.adb, &phone.store, &endpoint, &code("123456"))
        .await
        .unwrap();

    assert!(paired.device.is_some());
    assert!(!phone.log().lines().any(|l| l.starts_with("connect ")));
    let saved = phone.store.load_devices().unwrap();
    assert_eq!(saved[0].address, "10.0.0.2:4001");
}

#[tokio::test]
async fn wrong_code_is_reported_and_nothing_is_saved() {
    let phone = Phone::new(PAIRING, "");
    let endpoint = "10.0.0.2:3001".parse().unwrap();
    let result = pair(&phone.adb, &phone.store, &endpoint, &code("000000")).await;
    assert!(matches!(
        result,
        Err(WirelessError::Adb(AdbError::PairingFailed(_)))
    ));
    assert!(phone.store.load_devices().unwrap().is_empty());
}

#[tokio::test]
async fn reconnects_a_known_phone_after_its_port_changed() {
    let phone = Phone::new(CONNECT, "10.0.0.2:4001");
    connect(&phone.adb, &phone.store, None).await.unwrap();
    assert!(
        connect(&phone.adb, &phone.store, None)
            .await
            .unwrap()
            .already_connected
    );
    disconnect(&phone.adb, None).await.unwrap();

    // A stranger's phone appears too; it must not be contacted.
    phone.set(
        "services",
        "adb-OTHER-z9\t_adb-tls-connect._tcp\t10.0.0.9:9999\n\
         adb-PHONE-x1\t_adb-tls-connect._tcp\t10.0.0.2:5002\n",
    );
    phone.set("reachable", "10.0.0.2:5002");
    let connected = connect(&phone.adb, &phone.store, None).await.unwrap();
    assert_eq!(connected.device.serial, "10.0.0.2:5002");
    assert!(!phone.log().contains("10.0.0.9"));
    let saved = phone.store.load_devices().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].address, "10.0.0.2:5002");
}

#[tokio::test]
async fn several_unknown_phones_are_not_guessed_between() {
    let services = format!("{CONNECT}adb-OTHER-z9\t_adb-tls-connect._tcp\t10.0.0.9:9999\n");
    let phone = Phone::new(&services, "10.0.0.2:4001");
    assert!(matches!(
        connect(&phone.adb, &phone.store, None).await,
        Err(WirelessError::Ambiguous(found)) if found.len() == 2
    ));
    assert!(!phone.log().contains("connect 10."));
}

#[tokio::test]
async fn failed_connection_is_an_error_even_when_adb_exits_with_zero() {
    let phone = Phone::new("", "");
    let endpoint = "10.0.0.2:4001".parse().unwrap();
    assert!(matches!(
        connect(&phone.adb, &phone.store, Some(&endpoint)).await,
        Err(WirelessError::Adb(AdbError::ConnectFailed { .. }))
    ));
    assert!(matches!(
        disconnect(&phone.adb, None).await,
        Err(WirelessError::NothingConnected)
    ));
}

#[tokio::test]
async fn phone_saved_by_address_is_recognised_under_its_network_name() {
    let phone = Phone::new("", "10.0.0.2:4001");
    let endpoint = "10.0.0.2:4001".parse().unwrap();
    connect(&phone.adb, &phone.store, Some(&endpoint))
        .await
        .unwrap();
    assert_eq!(phone.store.load_devices().unwrap()[0].id, None);

    // Discovery starts working, repeats the phone per adapter, and the ADB server
    // has connected to it by itself.
    phone.set("services", &CONNECT.repeat(3));
    phone.set("connected", "adb-PHONE-x1._adb-tls-connect._tcp");
    let connected = connect(&phone.adb, &phone.store, None).await.unwrap();
    assert!(connected.already_connected);
    assert_eq!(phone.log().matches("\nconnect ").count(), 1);
    let saved = phone.store.load_devices().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].id.as_deref(), Some("adb-PHONE-x1"));
}

#[tokio::test]
async fn one_phone_announced_on_several_adapters_is_not_ambiguous() {
    let phone = Phone::new(&CONNECT.repeat(3), "10.0.0.2:4001");
    connect(&phone.adb, &phone.store, None).await.unwrap();
}
