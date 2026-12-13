//! Diagnostic tool: lists HID collections of the receivers and dumps what they send.
#[path = "../hid.rs"]
mod hid;
#[path = "../pslink.rs"]
mod pslink;

use hid::*;
use std::time::{Duration, Instant};

fn monsgeek_frame(cmd: &[u8]) -> Vec<u8> {
    // report id 0 + 64 bytes; bytes 0..7 sum to 0xFF (checksum at index 7)
    let mut r = vec![0u8; 65];
    r[1..1 + cmd.len()].copy_from_slice(cmd);
    let s: u8 = r[1..8].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    r[8] = 0xFF - s;
    r
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let listen_secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(12);

    println!("=== PS Link ===");
    match pslink::PsLink::load() {
        None => println!("sony_pslink_api.dll not loaded"),
        Some(p) => {
            for d in p.devices() {
                let (dt, vid, pid, w, u) = (d.device_type, d.vendor_id, d.product_id, d.is_connected_wirelessly, d.is_connected_via_usb);
                println!("dev type={dt} {vid:04X}:{pid:04X} name='{}' wireless={w} usb={u}", pslink::name_of(&d));
                match p.status(&d) {
                    Ok(s) => {
                        let b = s.battery;
                        let (lv, cs, cb, pe) = (b.level, b.charge_state, s.charging_battery, s.powered_externally);
                        println!("   battery level={lv} charge_state={cs} charging_battery={cb} powered_ext={pe}");
                    }
                    Err(e) => println!("   status error 0x{e:08X}"),
                }
            }
        }
    }

    println!("\n=== HID collections ===");
    let extra: Vec<u16> = args.iter().skip(2).filter_map(|s| u16::from_str_radix(s, 16).ok()).collect();
    let vids = if extra.is_empty() { vec![0x3151, 0x04F3, 0x054C] } else { extra };
    let list = enumerate(&vids);
    for i in &list {
        println!("{:04X}:{:04X} page={:04X} usage={:04X} in={} out={} feat={}\n   {}", i.vid, i.pid, i.usage_page, i.usage, i.in_len, i.out_len, i.feat_len, i.path);
    }

    // MonsGeek: feature-report commands on the vendor collection.
    for i in list.iter().filter(|i| i.vid == 0x3151 && i.usage_page == 0xFFFF && i.feat_len > 0) {
        let Some(d) = Device::open(i) else { println!("cannot open {}", i.path); continue };
        println!("\n--- MonsGeek feature probe usage={:04X}", i.usage);
        println!("plain get_feature: {:?}", d.get_feature(0).map(|b| hex(&b[..16.min(b.len())])));
        for cmd in [&[0xF7u8][..], &[0x8F][..]] {
            let f = monsgeek_frame(cmd);
            let ok = d.set_feature(&f);
            unsafe { Sleep(60) };
            let r = d.get_feature(0);
            println!("cmd {:02X} set={ok} -> {:?}", cmd[0], r.map(|b| hex(&b[..20.min(b.len())])));
            // dongle relay: FC then read
            let ok2 = d.set_feature(&{ let mut v = vec![0u8; 65]; v[1] = 0xFC; v });
            unsafe { Sleep(30) };
            let r2 = d.get_feature(0);
            println!("   FC set={ok2} -> {:?}", r2.map(|b| hex(&b[..20.min(b.len())])));
        }
    }

    // E9 Pro command: probe 1 04F3 e9 <cmd> <payload hex...>
    //   frame: 06 <cmd> <seq> 01 <sum of all other bytes> <payload>, 32 bytes; ack: GET 06 -> 06 01
    if let Some(pos) = args.iter().position(|a| a == "e9") {
        let cmd = u8::from_str_radix(&args[pos + 1], 16).unwrap();
        let payload: Vec<u8> = args[pos + 2..].iter().map(|s| u8::from_str_radix(s, 16).unwrap()).collect();
        let Some(info) = list.iter().find(|i| i.vid == 0x04F3 && i.usage_page == 0x000A && i.feat_len > 0) else { println!("no E9 config collection"); return };
        let d = Device::open(info).expect("open");
        let mut f = vec![0u8; 32];
        f[0] = 0x06; f[1] = cmd; f[2] = 0x40; f[3] = 0x01;
        f[5..5 + payload.len()].copy_from_slice(&payload);
        f[4] = f.iter().enumerate().filter(|(i, _)| *i != 4).fold(0u8, |a, (_, b)| a.wrapping_add(*b));
        let ok = d.set_feature_raw(&f);
        unsafe { Sleep(60) };
        let mut ack = vec![0u8; 32]; ack[0] = 0x06;
        let got = d.get_feature_raw(&mut ack);
        println!("sent {} set={ok} | ack get={got} {}", hex(&f[..12]), hex(&ack[..8]));
        return;
    }

    // Read-only: try GET_FEATURE with each report id on feature-capable collections.
    if args.iter().any(|a| a == "feat") {
        for i in list.iter().filter(|i| i.feat_len > 0 && i.vid == 0x04F3) {
            let Some(d) = Device::open(i) else { println!("cannot open {}", i.path); continue };
            println!("--- GET_FEATURE page={:04X} feat={}", i.usage_page, i.feat_len);
            for id in (0u8..=16).chain(0xB0..=0xFF) {
                if let Some(b) = d.get_feature(id) {
                    let last = b.iter().rposition(|&x| x != 0).unwrap_or(0);
                    println!("id {id:02X} ok: {}", hex(&b[..(last + 1).max(8).min(b.len())]));
                }
            }
        }
        return;
    }

    // XCTECH/AJAZZ receivers (249A:5C2F): output report 0x10 = device info.
    for i in list.iter().filter(|i| i.vid == 0x249A && i.in_len == 33 && i.out_len == 33) {
        let Some(d) = Device::open(i) else { println!("cannot open {}", i.path); continue };
        for attempt in 0..3 {
            let ok = d.write(&[0x00, 0x10]);
            println!("xctech query #{attempt} write={ok}");
            let end = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < end {
                if let Some(r) = d.read(500) { println!("   <- {}", hex(&r)); if r.get(1) == Some(&0x10) { break; } }
            }
        }
    }

    // Listen on every collection we can open with input reports.
    println!("\n=== listening {listen_secs}s for input reports ===");
    let devs: Vec<Device> = list.iter()
        .filter(|i| i.in_len > 0 && !(i.usage_page == 1 && (i.usage == 2 || i.usage == 6)))
        .filter_map(Device::open).collect();
    for d in &devs { println!("opened {:04X}:{:04X} page={:04X} usage={:04X}", d.info.vid, d.info.pid, d.info.usage_page, d.info.usage); }
    let end = Instant::now() + Duration::from_secs(listen_secs);
    let (tx, rx) = std::sync::mpsc::channel();
    for d in devs {
        let tx = tx.clone();
        std::thread::spawn(move || {
            while Instant::now() < end {
                if let Some(r) = d.read(500) {
                    let _ = tx.send(format!("{:04X}:{:04X} {:04X}/{:04X}: {}", d.info.vid, d.info.pid, d.info.usage_page, d.info.usage, hex(&r)));
                }
            }
        });
    }
    drop(tx);
    while let Ok(m) = rx.recv() {
        println!("{m}");
    }
}
