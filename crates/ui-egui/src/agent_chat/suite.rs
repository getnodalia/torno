//! The provider the person already chose in another Nodalia app, offered here as an agent.
//!
//! The Nodalia apps share one small settings file, `nodalia/assistant.json` in the person's
//! configuration folder (`assistant-torno.json` beside it wins, for Torno alone), and keep the
//! keys in the system keychain under one service, an account per provider. This module only
//! reads them: Torno never writes the file, and never stores or deletes a shared key.

use super::agents::{DEFAULT_REQUEST_TIMEOUT_S, Entry, Kind, normalize_url};
use super::backend::Secrets;
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The agent's id, in preferences and on the control channel.
pub const ID: &str = "nodalia";
/// The keychain service the Nodalia apps keep their keys under.
pub const KEYCHAIN_SERVICE: &str = "Nodalia Assistant";
/// The largest settings file read: the real one is under a kilobyte.
const FILE_CAP: u64 = 256 * 1024;
/// The longest server address taken from the file.
const URL_CAP: usize = 4096;

/// A provider the shared settings can name. The ids are also the keychain accounts.
struct Provider {
    id: &'static str,
    name: &'static str,
    kind: Kind,
    base_url: &'static str,
    /// The model used until the person picks one; empty when the endpoint has to be asked.
    model: &'static str,
    /// It does not answer without a key, so it is not offered without one. The others are servers
    /// of the person's own, whose address the file may change.
    needs_key: bool,
}

const PROVIDERS: &[Provider] = &[
    Provider {
        id: "claude",
        name: "Claude",
        kind: Kind::Anthropic,
        base_url: "https://api.anthropic.com/v1",
        model: "claude-sonnet-5-5",
        needs_key: true,
    },
    Provider { id: "openai", name: "OpenAI", kind: Kind::Api, base_url: "https://api.openai.com/v1", model: "", needs_key: true },
    Provider {
        id: "gemini",
        name: "Google Gemini",
        kind: Kind::Api,
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        model: "",
        needs_key: true,
    },
    Provider { id: "mistral", name: "Mistral AI", kind: Kind::Api, base_url: "https://api.mistral.ai/v1", model: "", needs_key: true },
    Provider { id: "openrouter", name: "OpenRouter", kind: Kind::Api, base_url: "https://openrouter.ai/api/v1", model: "", needs_key: true },
    Provider { id: "ollama", name: "Ollama", kind: Kind::Api, base_url: "http://localhost:11434/v1", model: "", needs_key: false },
    Provider { id: "custom", name: "OpenAI-compatible", kind: Kind::Api, base_url: "http://localhost:1234/v1", model: "", needs_key: false },
];

/// The shared provider, ready to use.
#[derive(Clone, Debug, PartialEq)]
pub struct Shared {
    pub name: String,
    pub kind: Kind,
    pub base_url: String,
    pub model: String,
    /// The provider's account in the shared keychain service.
    pub account: &'static str,
    /// The keychain holds a key for it (or could not say: connecting then shows why).
    pub key: bool,
}

impl Shared {
    /// The agent the picker shows. `model` is the one chosen in Torno, which wins over the file's.
    pub(super) fn entry(&self, model: Option<&String>) -> Entry {
        Entry {
            id: ID.to_string(),
            name: self.name.clone(),
            kind: self.kind,
            argv: Vec::new(),
            version: None,
            login: "",
            found: true,
            base_url: self.base_url.clone(),
            model: model.filter(|m| super::model_id_valid(m)).unwrap_or(&self.model).clone(),
            key: self.key,
            allow_insecure_http: false,
            request_timeout_s: DEFAULT_REQUEST_TIMEOUT_S,
            reasoning_effort: String::new(),
            problem: None,
            install: "",
        }
    }
}

/// The folder of the shared settings: `nodalia` in the person's configuration folder.
pub fn default_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if cfg!(target_os = "windows") {
        var("APPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library").join("Application Support")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))?
    };
    Some(base.join("nodalia"))
}

/// The provider chosen in `dir`, when there is one that can answer. The keychain may block: call
/// it off the window's thread.
pub fn detect(dir: &Path, secrets: &dyn Secrets) -> Option<Shared> {
    let own = dir.join("assistant-torno.json");
    let file = if own.is_file() { own } else { dir.join("assistant.json") };
    let mut text = String::new();
    std::fs::File::open(file).ok()?.take(FILE_CAP).read_to_string(&mut text).ok()?;
    chosen(&serde_json::from_str(&text).ok()?, &|account| secrets.get(account))
}

/// What the settings `v` choose. A file from a newer version, or one edited by hand, offers
/// nothing rather than something the person did not pick.
fn chosen(v: &Value, key: &dyn Fn(&str) -> Result<Option<String>, String>) -> Option<Shared> {
    if !v.is_object() || v.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let id = match v.get("provider") {
        Some(id) => id.as_str()?,
        None => "claude",
    };
    let p = PROVIDERS.iter().find(|p| p.id == id)?;
    let of = |field: &str| v.get(field).and_then(|m| m.get(p.id)).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let base_url = match of("addresses").filter(|_| !p.needs_key) {
        Some(url) if url.len() <= URL_CAP => normalize_url(url).ok()?,
        Some(_) => return None,
        None => p.base_url.to_string(),
    };
    let key = !matches!(key(p.id), Ok(None));
    if p.needs_key && !key {
        return None;
    }
    Some(Shared {
        name: format!("{} · Nodalia", p.name),
        kind: p.kind,
        base_url,
        model: of("models").filter(|m| super::model_id_valid(m)).unwrap_or(p.model).to_string(),
        account: p.id,
        key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn with_key(_: &str) -> Result<Option<String>, String> {
        Ok(Some("not-a-real-key".into()))
    }
    fn without_key(_: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    #[test]
    fn the_provider_chosen_in_another_app_is_offered_with_its_model() {
        let v = json!({"provider": "mistral", "models": {"mistral": " mistral-large ", "claude": "other"}, "unknown": 1});
        let s = chosen(&v, &with_key).unwrap();
        assert_eq!((s.name.as_str(), s.kind, s.account, s.key), ("Mistral AI · Nodalia", Kind::Api, "mistral", true));
        assert_eq!((s.base_url.as_str(), s.model.as_str()), ("https://api.mistral.ai/v1", "mistral-large"));
        let claude = chosen(&json!({}), &with_key).unwrap();
        assert_eq!((claude.kind, claude.model.as_str()), (Kind::Anthropic, "claude-sonnet-5-5"));
    }

    #[test]
    fn nothing_is_offered_when_it_could_not_answer_or_was_not_chosen() {
        assert_eq!(chosen(&json!({"provider": "claude"}), &without_key), None, "no key");
        assert_eq!(chosen(&json!({"provider": "claude", "enabled": false}), &with_key), None, "turned off");
        assert_eq!(chosen(&json!({"provider": "from-the-future"}), &with_key), None);
        assert_eq!(chosen(&json!({"provider": 3}), &with_key), None);
        assert_eq!(chosen(&json!([]), &with_key), None);
        assert_eq!(chosen(&json!({"provider": "custom", "addresses": {"custom": "file:///etc"}}), &with_key), None);
        assert_eq!(chosen(&json!({"provider": "custom", "addresses": {"custom": format!("http://{}", "a".repeat(9000))}}), &with_key), None);
    }

    /// A keychain that fails keeps the agent: connecting says what went wrong.
    #[test]
    fn a_keychain_error_is_left_for_the_connection_to_report() {
        assert!(chosen(&json!({"provider": "openai"}), &|_| Err("locked".into())).unwrap().key);
    }

    #[test]
    fn only_the_persons_own_servers_take_an_address() {
        let v = json!({"provider": "ollama", "addresses": {"ollama": "http://10.0.0.5:11434/v1/", "claude": "https://elsewhere.example"}});
        let s = chosen(&v, &without_key).unwrap();
        assert_eq!((s.base_url.as_str(), s.key, s.model.as_str()), ("http://10.0.0.5:11434/v1", false, ""));
        let claude = json!({"provider": "claude", "addresses": {"claude": "https://elsewhere.example"}});
        assert_eq!(chosen(&claude, &with_key).unwrap().base_url, "https://api.anthropic.com/v1", "the key goes to its own provider only");
    }
}
