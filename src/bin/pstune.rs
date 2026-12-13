//! Diagnostic: read (and optionally write) PS Link headset settings.
//!   pstune                 -> read everything
//!   pstune set <req> <hex bytes...>  -> raw Set request (for testing)
#[path = "../hid.rs"]
#[allow(dead_code)]
mod hid;
#[path = "../pslink.rs"]
#[allow(dead_code)]
mod pslink;

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ") }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(p) = pslink::PsLink::load() else { println!("PS Link API not available"); return };
    let Some(dev) = p.headset() else { println!("no headset connected"); return };
    println!("headset: {}", pslink::name_of(&dev));

    if args.get(1).map(|s| s.as_str()) == Some("set") {
        let req = u32::from_str_radix(args[2].trim_start_matches("0x"), 16).unwrap();
        let mut b: Vec<u8> = args[3..].iter().map(|s| u8::from_str_radix(s, 16).unwrap()).collect();
        println!("set 0x{req:X} [{}] -> {:?}", hex(&b), p.request(&dev, req, &mut b).map_err(|e| format!("0x{e:08X}")));
        return;
    }

    // Plain getters: find the accepted length.
    for (name, req) in [("GetSpeakerVolume", 0x64u32), ("GetSidetoneLevel", 0x66), ("GetMicMute", 0x68), ("GetGameChatBalance", 0x6A), ("GetEqPreset", 0x96), ("GetDeviceName", 0x0E)] {
        let mut done = false;
        for len in [1usize, 2, 4, 8, 64] {
            let mut b = vec![0u8; len];
            match p.request(&dev, req, &mut b) {
                Ok(()) => { println!("{name:20} len={len:2} -> {}", hex(&b)); done = true; break; }
                Err(0xEE000042) => continue, // InvalidLength
                Err(e) => { println!("{name:20} len={len:2} -> err 0x{e:08X}"); done = true; break; }
            }
        }
        if !done { println!("{name:20} no length accepted"); }
    }
    // Per-preset band values and names (preset id as u32 input).
    for preset in 0u32..6 {
        let mut b = vec![0u8; 9];
        b[..4].copy_from_slice(&preset.to_le_bytes());
        let r = p.request(&dev, 0x98, &mut b);
        let gains: Vec<i8> = b[4..9].iter().map(|&x| x as i8).collect();
        let mut n = vec![0u8; 68];
        n[..4].copy_from_slice(&preset.to_le_bytes());
        let rn = p.request(&dev, 0x9A, &mut n);
        let end = n[4..].iter().position(|&c| c == 0).unwrap_or(64);
        println!("preset {preset}: bands {:?} gains={gains:?} | name {:?} '{}'", r.map_err(|e| format!("{e:08X}")), rn.map_err(|e| format!("{e:08X}")), String::from_utf8_lossy(&n[4..4 + end]));
    }
}
