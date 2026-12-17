use crate::{model::Event, runtime::UiSender};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::System::{Com::*, Wmi::*},
};
unsafe fn value(object: &IWbemClassObject, name: &str) -> VARIANT {
    let mut v = VARIANT::default();
    let name = HSTRING::from(name);
    let _ = object.Get(PCWSTR(name.as_ptr()), 0, &mut v, None, None);
    v
}
unsafe fn number(object: &IWbemClassObject, name: &str) -> i32 {
    i32::try_from(&value(object, name)).unwrap_or(-1)
}
unsafe fn objects(service: &IWbemServices, query: &str) -> Vec<IWbemClassObject> {
    let mut result = vec![];
    if let Ok(items) = service.ExecQuery(
        &BSTR::from("WQL"),
        &BSTR::from(query),
        WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
        None,
    ) {
        loop {
            let mut next = [None];
            let mut n = 0;
            let _ = items.Next(500, &mut next, &mut n);
            if n == 0 {
                break;
            }
            if let Some(v) = next[0].take() {
                result.push(v);
            }
        }
    }
    result
}
unsafe fn set(service: &IWbemServices, percent: i32) -> Result<()> {
    let mut class = None;
    service.GetObject(
        &BSTR::from("WmiMonitorBrightnessMethods"),
        WBEM_GENERIC_FLAG_TYPE(0),
        None,
        Some(&mut class),
        None,
    )?;
    let Some(class) = class else {
        return Ok(());
    };
    let mut method = None;
    class.GetMethod(w!("WmiSetBrightness"), 0, &mut method, std::ptr::null_mut())?;
    let Some(method) = method else {
        return Ok(());
    };
    let input = method.SpawnInstance(0)?;
    input.Put(w!("Timeout"), 0, &VARIANT::from("0"), 0)?;
    input.Put(
        w!("Brightness"),
        0,
        &VARIANT::from(percent.clamp(0, 100)),
        0,
    )?;
    for object in objects(
        service,
        "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE",
    ) {
        let path = BSTR::try_from(&value(&object, "__PATH"))?;
        service.ExecMethod(
            &path,
            &BSTR::from("WmiSetBrightness"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            &input,
            None,
            None,
        )?;
    }
    Ok(())
}
pub fn start_brightness(ui: UiSender, stop: Arc<AtomicBool>, rx: mpsc::Receiver<i32>) {
    std::thread::spawn(move || unsafe {
        super::initialize();
        let result = (|| -> Result<IWbemServices> {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let service =
                locator.ConnectServer(&BSTR::from("ROOT\\WMI"), None, None, None, 0, None, None)?;
            let _ = CoSetProxyBlanket(
                &service,
                10,
                0,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            );
            Ok(service)
        })();
        let Ok(service) = result else { return };
        let events = service
            .ExecNotificationQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent WHERE Active=TRUE"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok();
        let mut last = -1;
        let mut poll = Instant::now() - Duration::from_secs(60);
        while !stop.load(Ordering::Acquire) {
            while let Ok(p) = rx.try_recv() {
                let _ = set(&service, p);
            }
            if poll.elapsed() > Duration::from_secs(if events.is_some() { 15 } else { 1 }) {
                poll = Instant::now();
                for o in objects(
                    &service,
                    "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE",
                ) {
                    let p = number(&o, "CurrentBrightness");
                    if p >= 0 && p != last {
                        last = p;
                        ui.send(Event::Brightness(p));
                    }
                }
            }
            if let Some(e) = &events {
                let mut next = [None];
                let mut n = 0;
                let _ = e.Next(100, &mut next, &mut n);
                if let Some(o) = next[0].take() {
                    let p = number(&o, "Brightness");
                    if p >= 0 && p != last {
                        last = p;
                        ui.send(Event::Brightness(p));
                    }
                }
            } else {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}
