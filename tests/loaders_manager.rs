//! Compare the synchronous loaders against pinned three.js 5f610f5.
//! The fixture keeps the behavioral tests available without JS or Node.

use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;
use three_rs::loaders::{
    Cache, FileData, FileLoader, Loader, LoadingManager, ResponseType, FILE_CACHE,
};
use three_rs::Error;

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/loading_manager.json")).unwrap()
}

#[test]
fn fixture_matches_live_three() {
    let three = three_rs::testing::three_js_dir();
    if !three.join("src/loaders/LoadingManager.js").exists() {
        assert!(std::env::var_os("CI").is_none(), "missing THREE_JS_DIR");
        eprintln!("no three.js checkout, using the committed oracle");
        return;
    }
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("loading_manager.json");
    let run = Command::new("node")
        .arg("tools/loading_manager_reference.mjs")
        .arg(three)
        .arg(&out)
        .output();
    let output = match run {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::env::var_os("CI").is_none() => {
            eprintln!("no node, using the committed oracle");
            return;
        }
        result => result.unwrap(),
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let live: Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
    assert_eq!(fixture(), live);
}

fn observe(manager: &LoadingManager, prefix: String) -> Rc<RefCell<Vec<Value>>> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let start = events.clone();
    let progress = events.clone();
    let error = events.clone();
    let load = events.clone();
    let n = prefix.len();
    manager
        .on_start(move |url, i, total| {
            start
                .borrow_mut()
                .push(json!(["start", &url[n..], i, total]))
        })
        .on_progress(move |url, i, total| {
            progress
                .borrow_mut()
                .push(json!(["progress", &url[n..], i, total]))
        })
        .on_error(move |url| error.borrow_mut().push(json!(["error", &url[n..]])))
        .on_load(move || load.borrow_mut().push(json!(["load"])));
    events
}

#[test]
fn loader_defaults_and_settings() {
    let mut base = Loader::new();
    let file = FileLoader::new();
    let shared = Rc::ptr_eq(&base.manager.abort_signal(), &file.manager.abort_signal());
    let response = match file.response_type {
        ResponseType::Text => "",
        other => panic!("unexpected default response type {other:?}"),
    };
    let enabled = FILE_CACHE.with_borrow(|cache| cache.enabled);
    assert_eq!(
        json!([
            shared,
            base.cross_origin,
            base.with_credentials,
            base.path,
            base.resource_path,
            base.request_header,
            Loader::DEFAULT_MATERIAL_NAME,
            response,
            file.mime_type,
            enabled
        ]),
        fixture()["defaults"]
    );
    base.set_path("root/")
        .set_resource_path("res/")
        .set_cross_origin("use-credentials")
        .set_with_credentials(true)
        .set_request_header([("a".into(), "b".into())].into());
    assert_eq!(base.path, "root/");
    assert_eq!(base.resource_path, "res/");
    assert_eq!(base.cross_origin, "use-credentials");
    assert!(base.with_credentials);
    assert_eq!(base.request_header["a"], "b");
    assert_eq!(file.path, "");
}

#[test]
fn counters_span_batches_and_errors_do_not_double_count() {
    let manager = LoadingManager::new();
    let events = observe(&manager, String::new());
    let other = manager.clone();
    manager.item_start("a");
    other.item_start("b");
    other.item_error("b");
    other.item_end("b");
    manager.item_end("a");
    manager.item_start("c");
    manager.item_end("c");
    assert_eq!(json!(*events.borrow()), fixture()["events"]);
}

#[test]
fn progress_can_extend_the_batch_without_borrowing_the_manager_twice() {
    let manager = LoadingManager::new();
    let other = manager.clone();
    let count = Rc::new(Cell::new(0));
    let done = count.clone();
    manager
        .on_load(move || done.set(done.get() + 1))
        .on_progress(move |url, _, _| {
            if url == "a" {
                other.item_start("b");
            }
        });
    manager.item_start("a");
    manager.item_end("a");
    assert_eq!(count.get(), 0);
    manager.item_end("b");
    assert_eq!(count.get(), 1);
    manager.clear_callbacks();
}

#[test]
fn url_normalization_handler_order_and_abort_generations() {
    let manager = LoadingManager::new();
    let first = manager.resolve_url("Cafe\u{301}/\u{1100}\u{1161}");
    manager.set_url_modifier(|url| format!("{url}/e\u{301}"));
    let second = manager.resolve_url("A\u{30a}.png");
    manager.clear_url_modifier();
    assert_eq!(
        json!([first, second, manager.resolve_url("../e\u{301}")]),
        fixture()["urls"]
    );

    let jpg = manager.add_handler(|s| s.to_ascii_lowercase().ends_with(".jpg"), Rc::new("jpg"));
    manager.add_handler(
        |s| {
            let name = s.to_ascii_lowercase();
            name.contains(".jpg") || name.ends_with(".png")
        },
        Rc::new("other"),
    );
    let lookup = |name| {
        manager
            .get_handler(name)
            .map(|v| *v.downcast::<&str>().unwrap())
    };
    let mut routes = ["a.jpg", "a.jpg", "b.JPG", "x.jpeg", "a.jpg.png"]
        .map(lookup)
        .to_vec();
    manager.remove_handler(&jpg).remove_handler(&jpg);
    routes.push(lookup("a.jpg"));
    assert_eq!(json!(routes), fixture()["routes"]);

    let old = manager.abort_signal();
    let same = Rc::ptr_eq(&old, &manager.abort_signal());
    let before = old.aborted();
    manager.abort();
    let new = manager.abort_signal();
    assert_eq!(
        json!([
            same,
            before,
            old.aborted(),
            Rc::ptr_eq(&old, &new),
            new.aborted()
        ]),
        fixture()["abort"]
    );
}

#[test]
fn blob_urls_and_explicit_cache_eviction() {
    let mut cache = Cache::new();
    cache.add("file:a", 1);
    cache.enabled = true;
    assert_eq!(cache.get("file:a"), None);
    for case in fixture()["cache"].as_array().unwrap() {
        let key = case[0].as_str().unwrap();
        cache.add(key, 5);
        assert_eq!(
            cache.get(key).is_some(),
            case[1].as_bool().unwrap(),
            "{key}"
        );
    }
    cache.add("file:a", 1);
    cache.add("file:b", 2);
    cache.enabled = false;
    assert_eq!(cache.get("file:a"), None);
    cache.remove("file:a");
    cache.add("file:b", 99);
    cache.enabled = true;
    assert_eq!(cache.get("file:a"), None);
    assert_eq!(cache.get("file:b"), Some(&2));
    cache.enabled = false;
    cache.clear();
    cache.enabled = true;
    assert_eq!(cache.get("file:b"), None);
}

#[test]
fn file_loader_matches_fetch_decoding_cache_and_error_order() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("local-loads");
    fs::create_dir_all(root.join("dir")).unwrap();
    fs::write(root.join("dir/café"), "\u{feff}{\"ok\":1}").unwrap();
    fs::write(root.join("dir/broken"), "{").unwrap();
    fs::write(root.join("dir/bytes"), [239, 187, 191, 65, 255]).unwrap();
    let prefix = format!("{}/", root.display());
    let manager = LoadingManager::new();
    let events = observe(&manager, prefix.clone());
    manager.set_url_modifier(move |url| format!("{prefix}{url}"));
    let mut file = FileLoader::with_manager(manager);
    file.set_path("dir/");
    FILE_CACHE.with_borrow_mut(|cache| cache.enabled = true);
    three_rs::io::start_recording();
    let first = file
        .set_response_type(ResponseType::Json)
        .load("cafe\u{301}")
        .unwrap();
    let same = file
        .set_response_type(ResponseType::ArrayBuffer)
        .load("café")
        .unwrap();
    let FileData::Json(data) = first.as_ref() else {
        panic!("expected JSON")
    };
    let mut failures = Vec::new();
    file.set_response_type(ResponseType::Json);
    for name in ["broken", "broken", "missing"] {
        match file.load(name) {
            Err(Error::Json {
                path: Some(path), ..
            }) if name == "broken" && path.ends_with("broken") => failures.push(name),
            Err(Error::Io { path, .. }) if name == "missing" && path.ends_with("missing") => {
                failures.push(name)
            }
            other => panic!("unexpected result for {name}: {other:?}"),
        }
    }
    FILE_CACHE.with_borrow_mut(|cache| {
        cache.enabled = false;
        cache.clear();
    });
    let text = file
        .set_mime_type("text/plain; charset=\"UTF-8\"")
        .set_response_type(ResponseType::Text)
        .load("bytes")
        .unwrap();
    let bytes = file
        .set_response_type(ResponseType::ArrayBuffer)
        .load("bytes")
        .unwrap();
    let blob = file
        .set_response_type(ResponseType::Blob)
        .load("bytes")
        .unwrap();
    let reads: Vec<_> = three_rs::io::stop_recording()
        .iter()
        .map(|p| {
            p.strip_prefix(&root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/")
        })
        .collect();
    let (FileData::Text(t), FileData::ArrayBuffer(b), FileData::Blob(c)) =
        (text.as_ref(), bytes.as_ref(), blob.as_ref())
    else {
        panic!("wrong response type")
    };
    let expected = fixture();
    assert_eq!(json!(reads), expected["reads"]);
    assert_eq!(json!(*events.borrow()), expected["files"]);
    assert_eq!(
        json!([data, Rc::ptr_eq(&first, &same), failures, t, b, c]),
        expected["decoded"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn abort_from_start_prevents_io_and_does_not_poison_the_next_load() {
    let loader = Rc::new(FileLoader::with_manager(LoadingManager::new()));
    let path = "tests/fixtures/loading_manager.json";
    for abort_manager in [true, false] {
        let weak = Rc::downgrade(&loader);
        loader.manager.on_start(move |_, _, _| {
            let loader = weak.upgrade().unwrap();
            if abort_manager {
                loader.manager.abort();
            } else {
                loader.abort();
            }
        });
        three_rs::io::start_recording();
        assert!(
            matches!(loader.load(path), Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::Interrupted)
        );
        assert!(three_rs::io::stop_recording().is_empty());
        loader.manager.clear_callbacks();
        assert!(loader.load(path).is_ok());
    }
}

#[test]
fn cache_keys_span_managers_and_unsupported_charsets_fail_closed() {
    let path = "tests/fixtures/loading_manager.json";
    let mut first = FileLoader::with_manager(LoadingManager::new());
    let mut second = FileLoader::with_manager(LoadingManager::new());
    let cached = first
        .set_path("tests/fixtures/")
        .set_response_type(ResponseType::Json);
    FILE_CACHE.with_borrow_mut(|cache| cache.enabled = true);
    let value = cached.load("loading_manager.json").unwrap();
    second.set_mime_type("text/plain; charset=iso-8859-1");
    assert!(Rc::ptr_eq(&value, &second.load(path).unwrap()));
    FILE_CACHE.with_borrow_mut(|cache| {
        cache.remove(&format!("file:{path}"));
        cache.enabled = false;
    });
    assert!(
        matches!(second.load(path), Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::Unsupported)
    );
    assert!(matches!(
        second
            .set_mime_type("text/plain")
            .load(path)
            .unwrap()
            .as_ref(),
        FileData::Text(_)
    ));
}

#[test]
fn route_changes_during_matching_apply_to_the_next_lookup() {
    let manager = LoadingManager::new();
    let other = manager.clone();
    let id = manager.add_handler(
        move |_| {
            other.add_handler(|_| true, Rc::new(Loader::new()));
            false
        },
        Rc::new("unreachable"),
    );
    assert!(manager.get_handler("picture.webp").is_none());
    manager.remove_handler(&id);
    assert!(manager.get_handler("picture.webp").unwrap().is::<Loader>());
}
