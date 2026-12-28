use std::fs;
use std::net::UdpSocket;
use std::path::Path;

use flutterlink_adb::{Adb, AdbError, PairingCode};
use flutterlink_config::Store;
use flutterlink_devices::{
    Connection, Lan, WirelessError, connect, disconnect, find_pairing_endpoint, list, pair, reverse,
};
use tempfile::TempDir;

const CONNECT: &str = "adb-PHONE-x1\t_adb-tls-connect._tcp\t10.0.0.2:4001\n";
const PAIRING: &str = "adb-PHONE-x1\t_adb-tls-pairing._tcp\t10.0.0.2:3001\n";

struct Phone {
    dir: TempDir,
    adb: Adb,
    store: Store,
    lan: Lan,
    /// Where the simulated phone receives questions. Nobody answers by default.
    radio: UdpSocket,
}

impl Phone {
    fn new(services: &str, reachable: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir
            .path()
            .join(format!("adb{}", std::env::consts::EXE_SUFFIX));
        install(Path::new(env!("CARGO_BIN_EXE_fake_adb")), &exe);
        let radio = UdpSocket::bind("127.0.0.1:0").unwrap();
        let phone = Self {
            lan: Lan::only(radio.local_addr().unwrap()),
            radio,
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

    /// Answers questions about `_adb-tls-connect` like a real phone does.
    fn answer(&self, id: &str, ip: [u8; 4], port: u16) {
        let radio = self.radio.try_clone().unwrap();
        let mut m = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 2];
        m.extend(b"\x10_adb-tls-connect\x04_tcp\x05local\0");
        m.extend([0, 12, 0, 1, 0, 0, 0, 120, 0, id.len() as u8 + 3]);
        let instance = m.len() as u8;
        m.push(id.len() as u8);
        m.extend(id.bytes());
        m.extend([0xc0, 12]);
        m.extend([
            0xc0, instance, 0, 33, 0x80, 1, 0, 0, 0, 120, 0, 8, 0, 0, 0, 0,
        ]);
        m.extend(port.to_be_bytes());
        m.extend([0xc0, instance]);
        m.extend([0xc0, instance, 0, 1, 0x80, 1, 0, 0, 0, 120, 0, 4]);
        m.extend(ip);
        std::thread::spawn(move || {
            let mut question = [0; 512];
            loop {
                // Windows reports here that an earlier asker has gone away.
                if let Ok((_, from)) = radio.recv_from(&mut question) {
                    let _ = radio.send_to(&m, from);
                }
            }
        });
    }

    fn reversed(&self) -> String {
        fs::read_to_string(self.dir.path().join("reversed")).unwrap()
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
    let endpoint = find_pairing_endpoint(&phone.adb, &phone.lan, &phone.store)
        .await
        .unwrap();
    assert_eq!(endpoint.to_string(), "10.0.0.2:3001");

    let paired = pair(
        &phone.adb,
        &phone.lan,
        &phone.store,
        &endpoint,
        &code("123456"),
    )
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
    let paired = pair(
        &phone.adb,
        &phone.lan,
        &phone.store,
        &endpoint,
        &code("123456"),
    )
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
    let result = pair(
        &phone.adb,
        &phone.lan,
        &phone.store,
        &endpoint,
        &code("000000"),
    )
    .await;
    assert!(matches!(
        result,
        Err(WirelessError::Adb(AdbError::PairingFailed(_)))
    ));
    assert!(phone.store.load_devices().unwrap().is_empty());
}

#[tokio::test]
async fn reconnects_a_known_phone_after_its_port_changed() {
    let phone = Phone::new(CONNECT, "10.0.0.2:4001");
    connect(&phone.adb, &phone.lan, &phone.store, None)
        .await
        .unwrap();
    assert!(
        connect(&phone.adb, &phone.lan, &phone.store, None)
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
    let connected = connect(&phone.adb, &phone.lan, &phone.store, None)
        .await
        .unwrap();
    assert_eq!(connected.device.serial, "10.0.0.2:5002");
    assert!(!phone.log().contains("10.0.0.9"));
    let saved = phone.store.load_devices().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].address, "10.0.0.2:5002");
}

const NETWORK_NAME: &str = "adb-PHONE-x1._adb-tls-connect._tcp";

#[tokio::test]
async fn one_phone_connected_several_ways_is_one_device() {
    let phone = Phone::new("", "");
    phone.set(
        "connected",
        &format!("{NETWORK_NAME}\n10.0.0.2:4001\nOTHER"),
    );
    let devices = list(&phone.adb).await.unwrap();
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].serial, "10.0.0.2:4001");
    assert_eq!(devices[0].other_serials, [NETWORK_NAME]);
    assert_eq!(devices[1].serial, "OTHER");

    phone.set(
        "connected",
        &format!("{NETWORK_NAME}\n10.0.0.2:4001\nPHONE"),
    );
    let device = list(&phone.adb).await.unwrap().pop().unwrap();
    assert_eq!(device.serial, "PHONE", "a cable is preferred");
    assert_eq!(device.other_serials.len(), 2);

    // Any of its serials can still be asked for.
    assert!(device.clone().through("OTHER").is_none());
    let wireless = device.through(NETWORK_NAME).unwrap();
    assert_eq!(wireless.serial, NETWORK_NAME);
    assert_eq!(wireless.connection, Connection::Wifi);
    assert!(wireless.other_serials.contains(&"PHONE".to_owned()));
}

#[tokio::test]
async fn different_phones_are_never_merged() {
    let phone = Phone::new("", "");
    // Two that share a made-up serial, and two cables that report the same one.
    for connected in ["CLONE1\nadb-CLONE2._adb-tls-connect._tcp", "USB1\nUSB2"] {
        phone.set("connected", connected);
        assert_eq!(list(&phone.adb).await.unwrap().len(), 2, "{connected}");
    }
}

#[tokio::test]
async fn disconnecting_closes_every_wireless_connection_of_one_phone() {
    let phone = Phone::new("", "");
    let both = format!("PHONE\n10.0.0.2:4001\n{NETWORK_NAME}");
    for target in [None, Some(NETWORK_NAME)] {
        phone.set("connected", &both);
        let serial = disconnect(&phone.adb, target).await.unwrap();
        assert_eq!(serial, target.unwrap_or("10.0.0.2:4001"));
        let left = list(&phone.adb).await.unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].serial, "PHONE");
        assert!(left[0].other_serials.is_empty());
    }

    phone.set(
        "connected",
        "10.0.0.2:4001\nadb-OTHER-z9._adb-tls-connect._tcp",
    );
    assert!(matches!(
        disconnect(&phone.adb, None).await,
        Err(WirelessError::Ambiguous(found)) if found.len() == 2
    ));
}

#[tokio::test]
async fn several_unknown_phones_are_not_guessed_between() {
    let services = format!("{CONNECT}adb-OTHER-z9\t_adb-tls-connect._tcp\t10.0.0.9:9999\n");
    let phone = Phone::new(&services, "10.0.0.2:4001");
    assert!(matches!(
        connect(&phone.adb, &phone.lan, &phone.store, None).await,
        Err(WirelessError::Ambiguous(found)) if found.len() == 2
    ));
    assert!(!phone.log().contains("connect 10."));
}

#[tokio::test]
async fn failed_connection_is_an_error_even_when_adb_exits_with_zero() {
    let phone = Phone::new("", "");
    let endpoint = "10.0.0.2:4001".parse().unwrap();
    assert!(matches!(
        connect(&phone.adb, &phone.lan, &phone.store, Some(&endpoint)).await,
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
    connect(&phone.adb, &phone.lan, &phone.store, Some(&endpoint))
        .await
        .unwrap();
    assert_eq!(phone.store.load_devices().unwrap()[0].id, None);

    // Discovery starts working, repeats the phone per adapter, and the ADB server
    // has connected to it by itself.
    phone.set("services", &CONNECT.repeat(3));
    phone.set("connected", "adb-PHONE-x1._adb-tls-connect._tcp");
    let connected = connect(&phone.adb, &phone.lan, &phone.store, None)
        .await
        .unwrap();
    assert!(connected.already_connected);
    assert_eq!(phone.log().matches("\nconnect ").count(), 1);
    let saved = phone.store.load_devices().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].id.as_deref(), Some("adb-PHONE-x1"));
}

#[tokio::test]
async fn one_phone_announced_on_several_adapters_is_not_ambiguous() {
    let phone = Phone::new(&CONNECT.repeat(3), "10.0.0.2:4001");
    connect(&phone.adb, &phone.lan, &phone.store, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn finds_a_phone_that_adb_does_not_see() {
    let phone = Phone::new("", "10.0.0.2:4001");
    // Saved by address only, as after `connect <address>`.
    let endpoint = "10.0.0.2:4001".parse().unwrap();
    connect(&phone.adb, &phone.lan, &phone.store, Some(&endpoint))
        .await
        .unwrap();
    disconnect(&phone.adb, None).await.unwrap();

    phone.set("reachable", "10.0.0.2:5002");
    phone.answer("adb-PHONE-x1", [10, 0, 0, 2], 5002);
    let connected = connect(&phone.adb, &phone.lan, &phone.store, None)
        .await
        .unwrap();
    assert_eq!(connected.device.serial, "10.0.0.2:5002");
    let saved = phone.store.load_devices().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].id.as_deref(), Some("adb-PHONE-x1"));
}

#[tokio::test]
async fn the_phones_own_answer_beats_an_old_port_remembered_by_adb() {
    let phone = Phone::new(CONNECT, "10.0.0.2:5002");
    phone.answer("adb-PHONE-x1", [10, 0, 0, 2], 5002);
    let connected = connect(&phone.adb, &phone.lan, &phone.store, None)
        .await
        .unwrap();
    assert_eq!(connected.device.serial, "10.0.0.2:5002");
}

#[tokio::test]
async fn reversed_ports_are_closed_again_except_those_already_open() {
    let phone = Phone::new("", "");
    let before = "UsbFfs tcp:8081 tcp:8081\n";
    phone.set("reversed", before);
    let ports = reverse(&phone.adb, "USB1", &[3000, 8081, 3000])
        .await
        .unwrap();
    assert_eq!(
        phone.reversed(),
        format!("{before}UsbFfs tcp:3000 tcp:3000\n")
    );
    assert!(phone.log().contains("-s USB1 reverse --no-rebind"));
    ports.close().await.unwrap();
    assert_eq!(phone.reversed(), before);
}

#[tokio::test]
async fn a_port_with_another_use_is_kept_and_nothing_stays_open() {
    let phone = Phone::new("", "");
    let before = "UsbFfs tcp:8081 tcp:9000\n";
    phone.set("reversed", before);
    let result = reverse(&phone.adb, "USB1", &[3000, 8081]).await;
    assert!(matches!(
        result,
        Err(AdbError::PortTaken { port: 8081, target }) if target == "tcp:9000"
    ));
    assert_eq!(phone.reversed(), before);

    // One that ADB refuses, after another was opened.
    assert!(reverse(&phone.adb, "USB1", &[3000, 1]).await.is_err());
    assert_eq!(phone.reversed(), before);
}

#[tokio::test]
async fn closing_reports_a_port_that_is_already_gone() {
    let phone = Phone::new("", "");
    phone.set("reversed", "");
    let ports = reverse(&phone.adb, "USB1", &[3000]).await.unwrap();
    phone.set("reversed", "");
    assert!(ports.close().await.is_err());
}

#[tokio::test]
async fn without_ports_adb_is_not_used() {
    let phone = Phone::new("", "");
    let ports = reverse(&phone.adb, "USB1", &[]).await.unwrap();
    ports.close().await.unwrap();
    assert_eq!(phone.log(), "");
}
