use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn clicking_increments_the_localized_panel() {
    for (language, title) in [("en", "Counter"), ("ru", "Счётчик"), ("es", "Contador")] {
        let mut child = Command::new(
            std::env::var_os("QIWE_COUNTER_TEST_BINARY")
                .or_else(|| std::env::var_os("IWE_COUNTER_TEST_BINARY"))
                .unwrap_or_else(|| env!("CARGO_BIN_EXE_iwe-counter").into()),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
        let mut input = child.stdin.take().unwrap();
        for message in [
            json!({"type":"initialize","language":language}),
            json!({"type":"event","id":"increment","action":{"type":"click"}}),
            json!({"type":"shutdown"}),
        ] {
            writeln!(input, "{message}").unwrap();
        }
        drop(input);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let records: Vec<Value> = String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["content"]["children"][0]["content"], title);
        assert_eq!(records[1]["content"]["children"][1]["content"], "1");
    }
}
