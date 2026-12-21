//! HT-160: makes a data folder a computer of its own for the Teams steps of the UI test (`scripts/teams-cage.sh`): its
//! database (made when there is none) gets a new device id and the name given, so two copies of one folder (the demo
//! data) are two computers to Hersir Cloud, as two Hersirs on two computers are, and "Taken by Ben on Laptop" says
//! whose computer. The device it was stays in `devices`, no longer this computer. Nothing else changes.
//! usage: cargo run -p gizai-core --example prep_teams -- <data dir> <computer name>
use gizai_core::{db::Db, devices, ids};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (Some(dir), Some(name)) = (a.get(1), a.get(2)) else {
        eprintln!("usage: prep_teams <data dir> <computer name>");
        std::process::exit(2);
    };
    std::fs::create_dir_all(dir).unwrap();
    let db = Db::open(&std::path::Path::new(dir).join("gizai.db")).unwrap();
    let id = ids::new_id();
    db.write(None, |w| {
        w.conn().execute("UPDATE devices SET is_self = 0 WHERE is_self = 1", [])?;
        w.conn().execute("INSERT INTO devices(id, created_at, name, is_self) VALUES (?1, ?2, ?3, 1)", rusqlite::params![id, ids::now_ms(), name])?;
        Ok(())
    })
    .unwrap();
    drop(db);
    // read back as Hersir will at its start
    let db = Db::open(&std::path::Path::new(dir).join("gizai.db")).unwrap();
    assert_eq!(db.device_id(), id);
    println!("{} {}", db.device_id(), devices::this_name(&db).unwrap_or_default());
}
