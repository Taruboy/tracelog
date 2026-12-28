//! 저장된 하루 기록을 요약해 보여 준다.
//! 사용법: cargo run --example dump -- <데이터 폴더> <YYYY-MM-DD>

use std::{collections::BTreeMap, error::Error, fs, path::Path};
use tracelog_core::format::{Kind, read_focus, read_slot};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [data, day] = args.as_slice() else {
        return Err("사용법: dump <데이터 폴더> <YYYY-MM-DD>".into());
    };
    let data = Path::new(data);

    let apps: serde_json::Value = serde_json::from_slice(&fs::read(data.join("apps.json"))?)?;
    let name = |id: u16| match id {
        0 => "(자리비움)".to_owned(),
        1 => "(알 수 없음)".to_owned(),
        _ => apps
            .as_array()
            .and_then(|a| a.iter().find(|a| a["id"] == id))
            .map_or(format!("#{id}?"), |a| a["exe_name"].to_string()),
    };

    let mut files: Vec<_> = fs::read_dir(data.join(day))?.collect::<Result<_, _>>()?;
    files.sort_by_key(|f| f.file_name());
    for f in files {
        let file = f.file_name().to_string_lossy().into_owned();
        let bytes = fs::read(f.path())?;
        println!("{file}: {} bytes", bytes.len());
        if !file.starts_with("slot_") {
            for (t, id) in read_focus(&bytes) {
                println!("  {t} {}", name(id));
            }
            continue;
        }
        let slot = read_slot(&bytes)?;
        let mut counts = BTreeMap::new();
        for (_, e) in &slot.events {
            let n = if e.kind == Kind::KeyZone {
                e.x.into()
            } else {
                1u32
            };
            *counts.entry(format!("{:?}", e.kind)).or_insert(0) += n;
        }
        println!("  {counts:?}");
        if let Some((_, s)) = slot.events.iter().find(|(_, e)| e.kind == Kind::Screen) {
            println!("  화면 {}x{}, 배율 {}%", s.x, s.y, u32::from(s.meta) * 5);
        }
        if let (Some(a), Some(b)) = (slot.events.first(), slot.events.last()) {
            println!("  {} ~ {} (Unix ms)", a.0, b.0);
        }
    }
    Ok(())
}
