use std::{fs::OpenOptions, io::Write};
use chrono::Local;

pub fn log(msg: impl AsRef<str>) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open("debug.log") {
        let _ = writeln!(f, "[{}] {}", Local::now().format("%H:%M:%S%.3f"), msg.as_ref());
    }
}
