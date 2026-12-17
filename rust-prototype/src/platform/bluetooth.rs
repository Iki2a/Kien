use crate::model::Event;
use crate::{model::*, runtime::UiSender};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Devices::{
        Bluetooth::{BluetoothDevice, BluetoothLEDevice},
        Enumeration::*,
    },
    Foundation::{Collections::IIterable, IPropertyValue},
};
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";
const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
const MAJOR: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
const MINOR: &str = "System.Devices.Aep.Bluetooth.Cod.Minor";
const APPEAR: &str = "System.Devices.Aep.Bluetooth.Le.Appearance.Category";
const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
#[derive(Clone)]
struct Node {
    id: String,
    classic: bool,
    connected: bool,
    notice: DeviceNotice,
}
fn property(d: &DeviceInformation, key: &str) -> Option<IPropertyValue> {
    d.Properties()
        .ok()?
        .Lookup(&HSTRING::from(key))
        .ok()?
        .cast()
        .ok()
}
fn number(d: &DeviceInformation, key: &str) -> Option<u32> {
    let p = property(d, key)?;
    p.GetUInt32()
        .ok()
        .or_else(|| p.GetUInt16().ok().map(u32::from))
        .or_else(|| p.GetUInt8().ok().map(u32::from))
        .or_else(|| p.GetInt32().ok().and_then(|v| v.try_into().ok()))
}
fn battery(id: &str) -> Option<u8> {
    let props: IIterable<HSTRING> = vec![HSTRING::from(BATTERY)].try_into().ok()?;
    let selector = HSTRING::from(format!(
        "System.Devices.ContainerId:=\"{{{}}}\"",
        id.trim_matches(['{', '}'])
    ));
    let nodes = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &selector,
        &props,
        DeviceInformationKind::Device,
    )
    .ok()?
    .get()
    .ok()?;
    nodes
        .into_iter()
        .find_map(|d| number(&d, BATTERY).filter(|p| *p <= 100).map(|p| p as u8))
}
fn query(classic: bool) -> Result<Vec<Node>> {
    let selector = if classic {
        BluetoothDevice::GetDeviceSelectorFromPairingState(true)?
    } else {
        BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?
    };
    let props: IIterable<HSTRING> =
        vec![CONNECTED, CONTAINER, ADDRESS, MAJOR, MINOR, APPEAR, BATTERY]
            .into_iter()
            .map(HSTRING::from)
            .collect::<Vec<_>>()
            .try_into()?;
    let devices = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &selector,
        &props,
        DeviceInformationKind::AssociationEndpoint,
    )?
    .get()?;
    let mut nodes = vec![];
    for d in devices {
        let id = property(&d, CONTAINER)
            .and_then(|v| v.GetGuid().ok())
            .filter(|g| *g != GUID::zeroed())
            .map(|g| format!("{g:?}"))
            .or_else(|| {
                property(&d, ADDRESS)
                    .and_then(|v| v.GetString().ok())
                    .map(|v| v.to_string_lossy().to_lowercase())
            })
            .unwrap_or(d.Id()?.to_string_lossy());
        let major = number(&d, MAJOR).unwrap_or(0);
        let minor = number(&d, MINOR).unwrap_or(0);
        let appear = number(&d, APPEAR).unwrap_or(0);
        let kind = match major {
            2 => DeviceKind::Phone,
            1 => DeviceKind::Computer,
            4 => {
                if [1, 2, 6].contains(&minor) {
                    DeviceKind::Headphones
                } else if minor == 5 {
                    DeviceKind::Speaker
                } else {
                    DeviceKind::Generic
                }
            }
            _ => match appear {
                1 => DeviceKind::Phone,
                2 => DeviceKind::Computer,
                _ => DeviceKind::Generic,
            },
        };
        nodes.push(Node {
            id,
            classic,
            connected: property(&d, CONNECTED)
                .and_then(|v| v.GetBoolean().ok())
                .unwrap_or(false),
            notice: DeviceNotice {
                name: d.Name()?.to_string_lossy(),
                battery: number(&d, BATTERY).filter(|v| *v <= 100).map(|v| v as u8),
                kind,
            },
        });
    }
    Ok(nodes)
}
pub fn start_bluetooth(ui: UiSender, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        super::initialize();
        let mut classic = vec![];
        let mut le = vec![];
        let mut connected = HashSet::<String>::new();
        let mut missing = HashMap::<String, Instant>::new();
        let mut first = true;
        while !stop.load(Ordering::Acquire) {
            if let Ok(n) = query(true) {
                classic = n;
            }
            if let Ok(n) = query(false) {
                le = n;
            }
            let mut groups = HashMap::<String, Vec<&Node>>::new();
            for n in classic.iter().chain(&le) {
                groups.entry(n.id.clone()).or_default().push(n);
            }
            let mut live = HashSet::new();
            for (id, nodes) in groups {
                let has_classic = nodes.iter().any(|n| n.classic);
                if let Some(n) = nodes
                    .iter()
                    .find(|n| n.connected && (!has_classic || n.classic))
                {
                    live.insert(id.clone());
                    missing.remove(&id);
                    if connected.insert(id.clone()) && !first {
                        let mut notice = n.notice.clone();
                        if notice.battery.is_none() && id.len() >= 32 {
                            notice.battery = battery(&id);
                        }
                        ui.send(Event::Device(notice));
                    }
                }
            }
            for id in connected.clone() {
                if !live.contains(&id) {
                    let since = missing.entry(id.clone()).or_insert_with(Instant::now);
                    if since.elapsed() >= Duration::from_secs(2) {
                        connected.remove(&id);
                        missing.remove(&id);
                    }
                }
            }
            first = false;
            for _ in 0..30 {
                if stop.load(Ordering::Acquire) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}
