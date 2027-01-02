use std::path::PathBuf;

use super::*;

fn file(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("rove-values-{}-{name}.json", std::process::id()));
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn works_without_a_file() {
    let values = Values::load(Path::new("/nowhere/playstation-values.json")).unwrap();
    assert!(!values.client_type.is_empty());
    assert!(values.sign_in.redirect.starts_with("https://"));
    assert!(values.phone_app.redirect.contains("://"));
}

#[test]
fn a_file_replaces_only_what_it_has() {
    let usual = Values::load(Path::new("/nowhere/playstation-values.json")).unwrap();
    let path = file("some", r#"{ "clientType": "newer" }"#);
    let values = Values::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(values.client_type, "newer");
    assert_eq!(values.session_key, usual.session_key);
    assert_eq!(values.phone_app.client_id, usual.phone_app.client_id);
}

#[test]
fn says_what_is_wrong_with_a_file() {
    for (name, text) in [("broken", "{"), ("short", r#"{ "vectorKey": "00" }"#)] {
        let path = file(name, text);
        let problem = Values::load(&path).err().unwrap().to_string();
        std::fs::remove_file(&path).unwrap();
        assert!(problem.contains(name), "{problem}");
    }
}
