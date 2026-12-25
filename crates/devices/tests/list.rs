use flutterlink_adb::{Adb, DeviceState};
use flutterlink_devices::{Connection, list};

#[tokio::test]
async fn lists_every_device_even_when_details_fail() {
    let adb = Adb::new(env!("CARGO_BIN_EXE_fake_adb"));
    let devices = list(&adb).await.unwrap();
    assert_eq!(devices.len(), 3);

    assert_eq!(devices[0].model.as_deref(), Some("Pixel 7"));
    assert_eq!(devices[0].android_version.as_deref(), Some("14"));
    assert_eq!(devices[0].api_level, Some(34));

    assert_eq!(devices[1].connection, Connection::Wifi);
    assert_eq!(devices[1].model.as_deref(), Some("Flaky"));
    assert_eq!(devices[1].android_version, None);

    assert_eq!(devices[2].state, DeviceState::Unauthorized);
    assert!(devices[2].hint().is_some());
}
