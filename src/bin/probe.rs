//! Diagnostic tool: lists HID collections of the receivers and dumps what they send.
#[path = "../hid.rs"]
mod hid;
#[path = "../pslink.rs"]
mod pslink;
#[path = "../kb.rs"]
mod kb;
#[path = "../u2.rs"]
mod u2;

use hid::*;
use std::time::{Duration, Instant};

/// 8BitDo Ultimate: `probe u2 read [file]`, `probe u2 write <file>`,
/// `probe u2 trig <0|1> <start> <end>` (profile in use).
fn u2_pids() -> Vec<(u16, u16, u16)> {
    let mut v: Vec<(u16, u16, u16)> = enumerate(&[u2::VID]).iter().filter(|i| i.pid != 0x2056).map(|i| (i.pid, i.out_len, i.in_len)).collect();
    v.sort();
    v.dedup();
    v
}

/// `probe u2 knock`: knock, log every PID the controller/receiver takes for
/// 8 s, and if a config interface shows up read info + config, then exit.
fn u2_knock() {
    println!("before: {:04X?}", u2_pids());
    let t0 = Instant::now();
    u2::knock_all();
    let mut last = Vec::new();
    let mut cfg_seen = false;
    while t0.elapsed() < Duration::from_secs(8) {
        let now = u2_pids();
        if now != last { println!("{:>5} ms: {:04X?}", t0.elapsed().as_millis(), now); last = now.clone(); }
        if now.iter().any(|p| u2::is_config(p.0)) { cfg_seen = true; break; }
        unsafe { Sleep(150) };
    }
    if cfg_seen {
        let Some(s) = u2::Session::open() else { println!("config iface present but open failed"); return };
        println!("info {:?}", s.info());
        match s.read_config() {
            Some(c) => { let sl = c.slot(); println!("read ok: LT {:?} RT {:?} P1 {} P2 {}", c.trigger(sl, 0), c.trigger(sl, 1), u2::output_label(c.key(sl, 18)), u2::output_label(c.key(sl, 19))); }
            None => println!("read failed"),
        }
        s.close();
    } else if let Some(info) = enumerate(&[u2::VID]).into_iter().find(|i| i.pid == 0x3109 && i.out_len >= 64) {
        // Receiver-only vendor mode: ask for info, then try the normal exit.
        if let Some(d) = Device::open(&info) {
            let mut c = vec![0u8; 64];
            c[..5].copy_from_slice(&[0x81, 0x05, 0x00, 0x21, 0x01]);
            d.write(&c);
            let end = Instant::now() + Duration::from_millis(800);
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                match d.read(left.as_millis().max(1) as u32) { Some(r) => println!("3109 reply: {}", hex(&r[..r.len().min(16)])), None => break }
            }
            let mut c = vec![0u8; 64]; c[..6].copy_from_slice(&[0x81, 0x11, 0x04, 0x07, 0x00, 0x01]); d.write(&c);
            unsafe { Sleep(15) };
            let mut c = vec![0u8; 64]; c[..5].copy_from_slice(&[0x81, 0x05, 0x00, 0x51, 0x02]); d.write(&c);
        }
    }
    unsafe { Sleep(3000) };
    println!("after: {:04X?}", u2_pids());
}

fn u2_cmd(args: &[String]) {
    if args.first().map(|a| a.as_str()) == Some("knock") { u2_knock(); return; }
    let t0 = Instant::now();
    let Some(s) = u2::Session::open() else { println!("controller not found / no config mode"); return };
    println!("config mode after {} ms, info {:?}", t0.elapsed().as_millis(), s.info());
    match args.first().map(|a| a.as_str()) {
        Some("read") => match s.read_config() {
            Some(c) => {
                let sl = c.slot();
                println!("profile {} | LT {:?} RT {:?} | LS {:?} RS {:?} | rumble {} {}", sl + 1,
                    c.trigger(sl, 0), c.trigger(sl, 1), c.stick(sl, 0), c.stick(sl, 1), c.rumble(sl, 0), c.rumble(sl, 1));
                for i in 0..20 { println!("  {:>5} -> {}", u2::INPUTS[i], u2::output_label(c.key(sl, i))); }
                if let Some(f) = args.get(1) { std::fs::write(f, &c.raw).unwrap(); println!("saved {f}"); }
            }
            None => println!("read failed"),
        },
        Some("write") => {
            let raw = std::fs::read(&args[1]).unwrap();
            assert_eq!(raw.len(), u2::CFG_LEN);
            println!("write: {}", s.write_config(&u2::Config { raw }));
        }
        Some("trig") => {
            let side: usize = args[1].parse().unwrap();
            let v = (args[2].parse().unwrap(), args[3].parse().unwrap());
            if let Some(mut c) = s.read_config() {
                let sl = c.slot();
                println!("before {:?}", c.trigger(sl, side));
                c.set_trigger(sl, side, v);
                println!("write: {}", s.write_config(&c));
                println!("after {:?}", s.read_config().map(|c| c.trigger(sl, side)));
            }
        }
        _ => println!("usage: probe u2 read [file] | write <file> | trig <side> <start> <end>"),
    }
    let t1 = Instant::now();
    s.close();
    println!("closed in {} ms (total {} ms)", t1.elapsed().as_millis(), t0.elapsed().as_millis());
}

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
    if args.get(1).map(|s| s.as_str()) == Some("u2") {
        u2_cmd(&args[2..]);
        return;
    }
    // Wired keyboard exploration: probe kbwired <pid hex>
    if args.get(1).map(|s| s.as_str()) == Some("kbwired") {
        let pid = u16::from_str_radix(&args[2], 16).unwrap();
        let all = enumerate(&[0x3151]);
        for i in all.iter().filter(|i| i.pid == pid) {
            println!("{:04X}:{:04X} page={:04X} usage={:04X} in={} out={} feat={}", i.vid, i.pid, i.usage_page, i.usage, i.in_len, i.out_len, i.feat_len);
        }
        let Some(info) = all.iter().find(|i| i.pid == pid && i.usage_page == 0xFFFF && i.usage == 2) else { println!("no FFFF:0002"); return };
        let d = Device::open(info).expect("open");
        for cmd in [0x8Fu8, 0xF7, 0x83, 0x84] {
            let mut f = vec![0u8; 65];
            f[1] = cmd;
            let s: u8 = f[1..8].iter().fold(0u8, |a, b| a.wrapping_add(*b));
            f[8] = 0xFF - s;
            let ok = d.set_feature_raw(&f);
            unsafe { Sleep(60) };
            let mut r = vec![0u8; 65];
            let got = d.get_feature_raw(&mut r);
            println!("cmd {cmd:02X} set={ok} get={got}: {}", hex(&r[1..24]));
        }
        // listen to vendor input collections for a few seconds
        let devs: Vec<Device> = all.iter().filter(|i| i.pid == pid && i.usage_page >= 0xFF00 && i.in_len > 0).filter_map(Device::open).collect();
        let end = Instant::now() + Duration::from_secs(6);
        while Instant::now() < end {
            for d in &devs { if let Some(r) = d.read(200) { println!("in {:04X}/{:04X}: {}", d.info.usage_page, d.info.usage, hex(&r[..r.len().min(24)])); } }
        }
        return;
    }
    // Single key test: probe kbone <index> <hid>  (writes, waits, reads, restores 0)
    if args.get(1).map(|s| s.as_str()) == Some("kbone") {
        let idx: u8 = args[2].parse().unwrap();
        let hid: u8 = args[3].parse().unwrap();
        let note = |e: kb::KbEvent| println!("  event {e:?}");
        println!("set -> {:?}", kb::handle(kb::KbCmd::SetFn(idx, [0, 0, hid, 0]), &note));
        unsafe { hid::Sleep(500) };
        if let kb::KbEvent::Ready { fnmap, .. } = kb::handle(kb::KbCmd::Read, &note) { println!("now {:?}", fnmap[idx as usize]); }
        println!("restore -> {:?}", kb::handle(kb::KbCmd::SetFn(idx, [0; 4]), &note));
        unsafe { hid::Sleep(500) };
        if let kb::KbEvent::Ready { fnmap, .. } = kb::handle(kb::KbCmd::Read, &note) { println!("now {:?}", fnmap[idx as usize]); }
        return;
    }
    // WASD -> arrows through the app's handler, verify, then back to factory.
    if args.get(1).map(|s| s.as_str()) == Some("kbwasd") {
        let note = |e: kb::KbEvent| println!("  event {e:?}");
        let arrows = vec![(14u8, [0, 0, 82, 0]), (9, [0, 0, 80, 0]), (15, [0, 0, 81, 0]), (21, [0, 0, 79, 0])];
        println!("set arrows -> {:?}", kb::handle(kb::KbCmd::SetFnMany(arrows), &note));
        if let kb::KbEvent::Ready { fnmap, .. } = kb::handle(kb::KbCmd::Read, &note) {
            println!("W={:?} A={:?} S={:?} D={:?}", fnmap[14], fnmap[9], fnmap[15], fnmap[21]);
        }
        let back = vec![(14u8, [0u8; 4]), (9, [0; 4]), (15, [0; 4]), (21, [0; 4])];
        println!("restore -> {:?}", kb::handle(kb::KbCmd::SetFnMany(back), &note));
        if let kb::KbEvent::Ready { fnmap, .. } = kb::handle(kb::KbCmd::Read, &note) {
            println!("W={:?} A={:?} S={:?} D={:?}", fnmap[14], fnmap[9], fnmap[15], fnmap[21]);
        }
        return;
    }
    // No-op write test: rewrite Fn+Esc and the LED with their current values, read back.
    if args.get(1).map(|s| s.as_str()) == Some("kbtest") {
        let Some(mut k) = kb::Kb::open() else { println!("keyboard not found"); return };
        for _ in 0..600 { if k.online() { break; } unsafe { hid::Sleep(100) }; }
        let led = k.read_led();
        println!("led before {led:?}");
        if let Some(l) = led { println!("write led same: {}", k.write_led(&l)); unsafe { hid::Sleep(200) }; println!("led after {:?}", k.read_led()); }
        let before = k.read_fn(0, 0).map(|m| m[4..8].to_vec());
        println!("fn esc before {before:?}");
        if let Some(b) = before {
            for layer in 0..2u8 { println!("write fn layer {layer} esc same: {}", k.write_fn_key(0, layer, 1, [b[0], b[1], b[2], b[3]])); unsafe { hid::Sleep(200) }; }
            println!("fn esc after {:?}", k.read_fn(0, 0).map(|m| m[4..8].to_vec()));
            // Real but reversible change on layer 0: Fn+Esc -> Esc, read, then restore.
            println!("set esc->Esc: {}", k.write_fn_key(0, 0, 1, [0, 0, 0x29, 0]));
            unsafe { hid::Sleep(200) };
            println!("fn esc changed {:?}", k.read_fn(0, 0).map(|m| m[4..8].to_vec()));
            println!("restore: {}", k.write_fn_key(0, 0, 1, [b[0], b[1], b[2], b[3]]));
            unsafe { hid::Sleep(200) };
            println!("fn esc restored {:?}", k.read_fn(0, 0).map(|m| m[4..8].to_vec()));
        }
        return;
    }
    // Read-only dump of the MonsGeek keyboard: `probe kbread`
    if args.get(1).map(|s| s.as_str()) == Some("kbread") {
        let Some(mut k) = kb::Kb::open() else { println!("keyboard not found"); return };
        println!("dongle={} status={:?}", k.is_dongle(), k.status());
        // Wait (up to 3 min) for the keyboard to wake up.
        for _ in 0..1800 {
            if k.online() { break; }
            unsafe { hid::Sleep(100) };
        }
        println!("now status={:?}", k.status());
        println!("device id = {:?}", k.device_id());
        println!("led = {:?}", k.read_led());
        for layer in 0..2u8 {
            match k.read_fn(0, layer) {
                None => println!("fn layer {layer}: read failed"),
                Some(m) => {
                    println!("fn layer {layer} ({} bytes):", m.len());
                    for (i, c) in m.chunks(4).enumerate() {
                        if c.iter().any(|&b| b != 0) { print!(" {i}:[{}]", hex(c)); }
                    }
                    println!();
                }
            }
        }
        return;
    }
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

    // MonsGeek 2.4G: probe 1 3151 kb <cmd hex bytes...>  (read-style command: send, wait, FC, read)
    if let Some(pos) = args.iter().position(|a| a == "kb") {
        let bytes: Vec<u8> = args[pos + 1..].iter().map(|s| u8::from_str_radix(s, 16).unwrap()).collect();
        let Some(info) = list.iter().find(|i| i.vid == 0x3151 && i.usage_page == 0xFFFF && i.usage == 2) else { println!("no kb"); return };
        let d = Device::open(info).expect("open");
        let raw = |cmd: &[u8]| -> Option<Vec<u8>> {
            let mut f = vec![0u8; 65];
            f[1..1 + cmd.len()].copy_from_slice(cmd);
            let s: u8 = f[1..8].iter().fold(0u8, |a, b| a.wrapping_add(*b));
            f[8] = 0xFF - s;
            if !d.set_feature_raw(&f) { return None; }
            // The dongle answers after a variable delay; until then GET echoes the command.
            for _ in 0..60 {
                unsafe { Sleep(15) };
                let mut r = vec![0u8; 65];
                if d.get_feature_raw(&mut r) && r[1] != cmd[0] { return Some(r[1..].to_vec()); }
            }
            None
        };
        // F7 status: [0]=can read [1]=kb battery [3]=kb offline [5]=can send [6]=device type
        let mut can_send = false;
        let mut last = String::new();
        for _ in 0..60 {
            let st = raw(&[0xF7]);
            let s = format!("{:?}", st.as_ref().map(|r| hex(&r[..10])));
            if s != last { println!("F7 status: {s}"); last = s; }
            if st.map_or(false, |r| r[5] == 1 && r[3] == 0) { can_send = true; break; }
            unsafe { Sleep(200) };
        }
        if !can_send { println!("dongle never ready to send"); return; }
        let _ = d.set_feature_raw(&{ let mut v = vec![0u8; 65]; v[1] = 0xF6; v[2] = 0x0A; v });
        unsafe { Sleep(30) };
        let mut f = vec![0u8; 65];
        f[1..1 + bytes.len()].copy_from_slice(&bytes);
        let s: u8 = f[1..8].iter().fold(0u8, |a, b| a.wrapping_add(*b));
        f[8] = 0xFF - s;
        println!("send {} ok={}", hex(&f[1..10]), d.set_feature_raw(&f));
        let mut can_read = false;
        for _ in 0..10 {
            unsafe { Sleep(100) };
            let st = raw(&[0xF7]);
            if st.as_ref().map_or(false, |r| r[0] == 1) { can_read = true; break; }
        }
        println!("can_read={can_read}");
        let _ = d.set_feature_raw(&{ let mut v = vec![0u8; 65]; v[1] = 0xFC; v });
        unsafe { Sleep(30) };
        let mut r = vec![0u8; 65];
        let ok = d.get_feature_raw(&mut r);
        println!("reply ok={ok}: {}", hex(&r[1..65]));
        return;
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
