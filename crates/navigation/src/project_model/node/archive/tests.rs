use super::*;
use std::io::Write;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[test]
fn a_verified_archive_opens_offline_and_a_mismatched_checksum_leaves_the_cache_empty() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("leaf.zip");
    let mut archive = ZipWriter::new(fs::File::create(&input).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (file, text) in [
        (
            "node_modules/leaf/package.json",
            r#"{"name":"leaf","main":"src/index.js"}"#,
        ),
        (
            "node_modules/leaf/src/index.js",
            "export const answer = 42;",
        ),
        ("node_modules/other/index.js", "unrelated"),
    ] {
        archive.start_file(file, options).unwrap();
        archive.write_all(text.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
    let cache = temp.path().join("cache");
    let mut request = Request {
        path: input.clone(),
        name: "leaf".into(),
        checksum: "0".repeat(128),
    };
    assert!(unpack(&request, &cache).is_err());
    assert!(!cache.exists());
    request.checksum = format!("{:x}", Sha512::digest(fs::read(&input).unwrap()));
    let source = unpack(&request, &cache).unwrap();
    assert_eq!(
        fs::read_to_string(&source).unwrap(),
        "export const answer = 42;"
    );
    assert!(source.metadata().unwrap().permissions().readonly());
    assert!(
        !cache
            .join(&request.checksum)
            .join("node_modules/other")
            .exists()
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(unpack(&request, &cache).unwrap(), source);
}
