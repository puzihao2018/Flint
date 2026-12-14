//! Embeds the data-only recipes in `registry/`: every `<id>.recipe.yaml`, with
//! its catalog `<id>.json` and its dependency locks `<id>-*.lock`. Adding a
//! recipe needs no Rust: drop the files in and rebuild.
//!
//! Also embeds the release signing public key from src-tauri/tauri.conf.json,
//! which verifies the online catalog as it verifies app updates.
use std::{env, fs, path::PathBuf};

fn main() {
    let registry = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../registry");
    println!("cargo:rerun-if-changed={}", registry.display());
    let mut names: Vec<String> = fs::read_dir(&registry)
        .map(|d| {
            d.filter_map(|e| e.ok()?.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut out = String::from(
        "/// (lock file name, lock text).\n\
         pub(crate) type Lock = (&'static str, &'static str);\n\
         /// (recipe.yaml, catalog JSON, locks) for each data recipe.\n\
         pub(crate) const DATA_RECIPES: &[(&str, &str, &[Lock])] = &[\n",
    );
    for name in &names {
        let Some(id) = name.strip_suffix(".recipe.yaml") else {
            continue;
        };
        let path = |file: &str| {
            let p = registry.join(file).canonicalize().unwrap_or_else(|_| {
                panic!("registry/{file} is missing (needed by registry/{name})")
            });
            println!("cargo:rerun-if-changed={}", p.display());
            format!("{:?}", p.display().to_string())
        };
        out += &format!(
            "    (include_str!({}), include_str!({}), &[\n",
            path(name),
            path(&format!("{id}.json"))
        );
        let prefix = format!("{id}-");
        for lock in names
            .iter()
            // <id>-<version>-..., and versions start with a digit, so
            // `a-1.0-...` is never taken for recipe `a-b`'s locks.
            .filter(|n| {
                n.ends_with(".lock")
                    && n.strip_prefix(&prefix)
                        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
            })
        {
            out += &format!("        ({lock:?}, include_str!({})),\n", path(lock));
        }
        out += "    ]),\n";
    }
    out += "];\n";
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("data_recipes.rs"),
        out,
    )
    .unwrap();

    let conf = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../src-tauri/tauri.conf.json");
    println!("cargo:rerun-if-changed={}", conf.display());
    let conf: serde_json::Value =
        serde_json::from_slice(&fs::read(&conf).expect("src-tauri/tauri.conf.json")).unwrap();
    let key = conf["plugins"]["updater"]["pubkey"]
        .as_str()
        .expect("plugins.updater.pubkey in tauri.conf.json");
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("catalog_key.rs"),
        format!(
            "/// The release signing public key (base64 minisign key file).\n\
             pub(crate) const PUBLIC_KEY: &str = {key:?};\n"
        ),
    )
    .unwrap();
}
