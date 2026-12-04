use badges::{Badge, Label};
use std::io;

fn main() -> io::Result<()> {
    let badge = Badge(3);
    let label = badge.label();
    println!("{label}");
    let _accent = badges::accent_name();
    let _number = badges::twice!(3);
    Ok(())
}
