use flint_core::{engine::Engine, host};
use serde_json::json;
use std::path::PathBuf;

#[test]
fn one_host_per_folder_and_requests_and_events_over_the_socket() {
    let root = tempfile::tempdir().unwrap();
    let lock = host::lock(root.path()).unwrap();
    let busy = host::lock(root.path()).err().expect("second host refused");
    assert_eq!(busy.code(), "host_busy");

    let engine = Engine::new(root.path().to_path_buf(), PathBuf::from("/missing-uv")).unwrap();
    host::serve(engine, root.path(), &lock, "test").unwrap();

    let mut client = host::Client::connect(root.path()).unwrap();
    let hello = client.call("hello", None).unwrap().unwrap();
    assert_eq!(hello["host"], "test");
    let snapshot = client.call("snapshot", None).unwrap().unwrap();
    assert!(snapshot["services"].is_array());
    let missing = client
        .call("get", Some(json!({"id": "nope"})))
        .unwrap()
        .unwrap_err();
    assert_eq!(missing.code, "service_not_found");
    assert!(!missing.message.is_empty());
    let unknown = client.call("format_disk", None).unwrap().unwrap_err();
    assert_eq!(unknown.code, "raw");

    let mut events = host::Client::connect(root.path()).unwrap();
    let before = events.subscribe().unwrap();
    assert_eq!(before["services"], snapshot["services"]);
    let id = client
        .call(
            "add_release",
            Some(json!({"recipe": "mineru", "version": "4.0.12"})),
        )
        .unwrap()
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    loop {
        let event = events.next_event().unwrap();
        if event["event"] == "service_changed" && event["service"]["config"]["id"] == id {
            break;
        }
    }
    drop(lock);
    host::lock(root.path()).expect("lock released with its owner");
}
