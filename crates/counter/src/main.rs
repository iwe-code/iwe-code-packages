//! Count button presses through the QIWE Code module protocol.

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

fn labels(language: &str) -> serde_json::Result<Value> {
    serde_json::from_str(match language.split('-').next() {
        Some("ru") => include_str!("../locales/ru.json"),
        Some("es") => include_str!("../locales/es.json"),
        _ => include_str!("../locales/en.json"),
    })
}

fn panel(count: u64, labels: &Value) -> Value {
    json!({"type":"panel","content":{"type":"column","spacing":8,"children":[
        {"type":"text","style":"heading","content":labels["heading"]},
        {"type":"text","content":count.to_string()},
        {"type":"button","id":"increment","label":labels["button"],"style":"primary"}
    ]}})
}

fn main() -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    let mut count = 0u64;
    let mut messages = labels("en")?;
    for line in io::stdin().lock().lines() {
        let message: Value = serde_json::from_str(&line?)?;
        match message["type"].as_str() {
            Some("initialize") => messages = labels(message["language"].as_str().unwrap_or("en"))?,
            Some("event")
                if message["id"] == "increment" && message["action"]["type"] == "click" =>
            {
                count = count.saturating_add(1)
            }
            Some("shutdown") => break,
            _ => continue,
        }
        serde_json::to_writer(&mut stdout, &panel(count, &messages))?;
        writeln!(stdout)?;
        stdout.flush()?;
    }
    Ok(())
}
