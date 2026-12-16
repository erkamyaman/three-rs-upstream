use serde_json::json;
use three_rs::loaders::{AnimationLoader, LoaderUtils};

#[test]
fn preserve_order_fps_uuid_and_reject_malformed_later_clips() {
    let loader = AnimationLoader::new();
    let first = json!({"name":"walk","uuid":"walk-1","fps":30,"tracks":[
        {"type":"number","name":".weight","times":[0,30],"values":[0,1]}
    ]});
    let data = json!([first,{"name":"stop","tracks":[]}]);
    let clips = loader.parse(&data).unwrap();
    assert_eq!(clips.len(), 2);
    assert_eq!(clips[0].uuid, "walk-1");
    assert_eq!(clips[0].tracks[0].times, [0., 1.]);
    assert_eq!(clips[1].name, "stop");
    assert!(loader.parse(&json!([])).unwrap().is_empty());
    for invalid in [
        json!({}),
        json!([first, null]),
        json!([{"tracks":{}}]),
        json!([{"tracks":[{"type":"bad"}]}]),
    ] {
        assert!(loader.parse(&invalid).is_err());
    }
    let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("clip-array.json");
    std::fs::write(&file, data.to_string()).unwrap();
    assert_eq!(loader.load(&file).unwrap()[0].duration, 1.);
    std::fs::write(&file, "[").unwrap();
    let err = loader.load(&file).err().unwrap();
    assert!(err.to_string().contains("clip-array.json"));
    std::fs::remove_file(file).unwrap();
}

#[test]
fn resolve_asset_urls_without_normalizing_relative_paths() {
    let base = "HTTPS://host:1337/tree/";
    assert_eq!(LoaderUtils::extract_url_base("café/木.png"), "café/");
    assert_eq!(LoaderUtils::extract_url_base("file"), "./");
    for (asset, want) in [
        ("", ""),
        ("//other/a", "//other/a"),
        ("/map", "HTTPS://host:1337/map"),
        ("../map", "HTTPS://host:1337/tree/../map"),
        ("BlOb:foo", "BlOb:foo"),
        ("data:,x", "data:,x"),
        ("data:no", "HTTPS://host:1337/tree/data:no"),
    ] {
        assert_eq!(LoaderUtils::resolve_url(asset, base), want);
    }
}
