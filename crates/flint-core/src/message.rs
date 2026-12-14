//! Messages the engine returns: errors, progress stages and log lines.
//!
//! A message is a stable `code` plus named parameters, never a prebuilt
//! sentence. Front ends translate the code (the desktop UI imports the same
//! `messages.json` catalog), and scripts or agents can branch on it.
//! `Display` renders English, Flint's working language, which service logs,
//! the CLI and agents see; [`Message::render`] takes any catalog locale.
use serde::{ser::SerializeMap, Serialize, Serializer};
use std::{collections::HashMap, fmt, sync::OnceLock};

/// Builds a [`Message`]: `msg!("port_in_use", port = 3000)`.
#[macro_export]
macro_rules! msg {
    ($code:literal $(, $key:ident = $value:expr)* $(,)?) => {
        $crate::message::Message::new(
            $code,
            vec![$((stringify!($key), $crate::message::Param::from($value))),*],
        )
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    code: &'static str,
    params: Vec<(&'static str, Param)>,
}

/// A parameter is literal text (a port, a path, an OS error) or another message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Param {
    Text(String),
    Message(Box<Message>),
}

impl Message {
    pub fn new(code: &'static str, params: Vec<(&'static str, Param)>) -> Self {
        Self { code, params }
    }
    /// Text that has no catalog entry, such as an operating-system error.
    pub fn raw(text: impl fmt::Display) -> Self {
        msg!("raw", text = text.to_string())
    }
    pub fn code(&self) -> &'static str {
        self.code
    }
    /// The same message with one more parameter.
    pub fn with(mut self, key: &'static str, value: impl Into<Param>) -> Self {
        self.params.push((key, value.into()));
        self
    }
    pub fn param(&self, key: &str) -> Option<&Param> {
        self.params.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }
    /// Renders the message in `locale` ("zh-CN" or "en"); unknown codes render as the code.
    pub fn render(&self, locale: &str) -> String {
        let template = catalog()
            .get(self.code)
            .and_then(|t| t.get(locale).or_else(|| t.get("en")))
            .map(String::as_str)
            .unwrap_or(self.code);
        let mut output = String::new();
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            let Some(len) = rest[start + 1..].find('}') else {
                break;
            };
            let key = &rest[start + 1..start + 1 + len];
            output.push_str(&rest[..start]);
            match self.param(key) {
                Some(Param::Text(text)) => output.push_str(text),
                Some(Param::Message(inner)) => output.push_str(&inner.render(locale)),
                None => output.push_str(&rest[start..start + len + 2]),
            }
            rest = &rest[start + len + 2..];
        }
        output.push_str(rest);
        output
    }
}

type Catalog = HashMap<String, HashMap<String, String>>;
fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../messages.json")).expect("valid messages.json")
    })
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render("en"))
    }
}
impl std::error::Error for Message {}

/// `{"code": "...", "params": {...}, "message": "<English>"}`; nested messages
/// serialize the same way, so a client can translate every level.
impl Serialize for Message {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Params<'a>(&'a [(&'static str, Param)]);
        impl Serialize for Params<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut map = serializer.serialize_map(Some(self.0.len()))?;
                for (key, value) in self.0 {
                    match value {
                        Param::Text(text) => map.serialize_entry(key, text)?,
                        Param::Message(inner) => map.serialize_entry(key, inner)?,
                    }
                }
                map.end()
            }
        }
        let mut map = serializer.serialize_map(Some(3))?;
        map.serialize_entry("code", self.code)?;
        map.serialize_entry("params", &Params(&self.params))?;
        map.serialize_entry("message", &self.render("en"))?;
        map.end()
    }
}

impl From<Message> for Param {
    fn from(value: Message) -> Self {
        Param::Message(Box::new(value))
    }
}
impl From<&Message> for Param {
    fn from(value: &Message) -> Self {
        Param::Message(Box::new(value.clone()))
    }
}
impl From<String> for Param {
    fn from(value: String) -> Self {
        Param::Text(value)
    }
}
impl From<&str> for Param {
    fn from(value: &str) -> Self {
        Param::Text(value.to_owned())
    }
}
impl From<&String> for Param {
    fn from(value: &String) -> Self {
        Param::Text(value.clone())
    }
}
macro_rules! numeric_params {
    ($($t:ty),*) => {$(impl From<$t> for Param {
        fn from(value: $t) -> Self { Param::Text(value.to_string()) }
    })*};
}
numeric_params!(u16, u32, u64, usize, i32, std::process::ExitStatus);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_nested_messages_in_each_locale() {
        let inner = msg!("install_cancelled");
        let m = msg!("operation_cancelled", error = inner);
        assert_eq!(m.render("zh-CN"), "操作已取消：安装已取消");
        assert_eq!(m.to_string(), m.render("en"));
        assert_eq!(
            m.render("en"),
            "Operation cancelled: Installation cancelled"
        );
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["code"], "operation_cancelled");
        assert_eq!(json["params"]["error"]["code"], "install_cancelled");
        assert_eq!(
            json["message"],
            "Operation cancelled: Installation cancelled"
        );
        assert_eq!(Message::raw("disk full").render("en"), "disk full");
        // A literal ${port} in a parameter is data, never re-expanded.
        let p = msg!("placeholder_unsupported", placeholder = "${unknown}");
        assert_eq!(p.render("en"), "Unsupported placeholder: ${unknown}");
    }

    /// Every code passed to msg! in the sources must exist in the catalog, with the
    /// same placeholders in every locale, and nothing in the catalog is unused.
    #[test]
    fn catalog_matches_the_code() {
        let placeholders = |s: &str| {
            let mut keys: Vec<String> = s
                .split('{')
                .skip(1)
                .filter_map(|p| p.split_once('}').map(|(k, _)| k.to_owned()))
                .collect();
            keys.sort();
            keys
        };
        for (code, texts) in catalog() {
            let zh = &texts["zh-CN"];
            assert_eq!(placeholders(zh), placeholders(&texts["en"]), "{code}");
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut used = std::collections::BTreeSet::new();
        let mut stack = vec![root.join("flint-core/src"), root.join("../src-tauri/src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for part in text.split("msg!(").skip(1) {
                        if let Some(rest) = part.trim_start().strip_prefix('"') {
                            let code = rest.split('"').next().unwrap();
                            if !code.is_empty()
                                && code.chars().all(|c| {
                                    c.is_ascii_lowercase() || c.is_ascii_digit() || "_.".contains(c)
                                })
                            {
                                used.insert(code.to_owned());
                            }
                        }
                    }
                }
            }
        }
        for code in &used {
            assert!(
                catalog().contains_key(code),
                "missing from messages.json: {code}"
            );
        }
        for code in catalog().keys() {
            assert!(used.contains(code), "unused in messages.json: {code}");
        }
    }
}
