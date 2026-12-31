//! The Secret Service, spoken with `secret-service` 5 (zbus 5). The `keyring`
//! crate 3 stays on zbus 4 (RUSTSEC-2026-0740), so Torno does this itself on
//! Linux and the BSDs; Windows still goes through `keyring`.
//! Items are made and found exactly as `keyring` 3 did, so what earlier
//! versions saved is still there.

use std::collections::HashMap;

use secret_service::EncryptionType;
use secret_service::blocking::{Item, SecretService};

#[derive(Debug)]
pub(crate) enum Error {
    /// Nothing is stored under this service and user.
    NoEntry,
    /// More than one item matches, so none can be picked.
    Ambiguous,
    /// The stored secret is not UTF-8.
    NotText,
    Service(secret_service::Error),
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoEntry => f.write_str("no matching entry found in the keyring"),
            Self::Ambiguous => f.write_str("more than one keyring item matches"),
            Self::NotText => f.write_str("the stored secret is not text"),
            Self::Service(e) => write!(f, "keyring failure: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<secret_service::Error> for Error {
    fn from(e: secret_service::Error) -> Self {
        Self::Service(e)
    }
}

/// One password in the default collection.
pub(crate) struct Entry {
    service: String,
    user: String,
}

impl Entry {
    pub(crate) fn new(service: &str, user: &str) -> Result<Self> {
        Ok(Self { service: service.to_owned(), user: user.to_owned() })
    }

    /// What a new item carries, as `keyring` 3 set it.
    fn attributes(&self) -> HashMap<&str, &str> {
        let mut all = self.search();
        all.insert("application", "rust-keyring");
        all
    }

    fn search(&self) -> HashMap<&str, &str> {
        HashMap::from([("service", self.service.as_str()), ("username", self.user.as_str()), ("target", "default")])
    }

    /// Run `f` on the one item of this service and user.
    fn with_item<T>(&self, ss: &SecretService<'_>, f: impl FnOnce(&Item<'_>) -> Result<T>) -> Result<T> {
        let found = ss.search_items(self.search())?;
        let items: Vec<_> = found.unlocked.into_iter().chain(found.locked).collect();
        if !items.is_empty() {
            return only(items, f);
        }
        // Items saved before `keyring` set `target`.
        let mut old = self.search();
        old.remove("target");
        let collection = ss.get_default_collection()?;
        let items = collection.search_items(old)?;
        only(items, f)
    }

    pub(crate) fn get_password(&self) -> Result<String> {
        let ss = SecretService::connect(EncryptionType::Dh)?;
        let secret = self.with_item(&ss, |item| Ok(item.get_secret()?))?;
        String::from_utf8(secret).map_err(|_| Error::NotText)
    }

    pub(crate) fn set_password(&self, password: &str) -> Result<()> {
        let ss = SecretService::connect(EncryptionType::Dh)?;
        // "text/plain": libsecret gives no other type back as a password.
        let replaced = self.with_item(&ss, |item| Ok(item.set_secret(password.as_bytes(), "text/plain")?));
        match replaced {
            Err(Error::NoEntry) => {}
            other => return other,
        }
        let collection = ss.get_default_collection()?;
        if collection.is_locked()? {
            collection.unlock()?;
        }
        collection.create_item(&format!("{}@{}:default", self.user, self.service), self.attributes(), password.as_bytes(), true, "text/plain")?;
        Ok(())
    }

    pub(crate) fn delete_credential(&self) -> Result<()> {
        let ss = SecretService::connect(EncryptionType::Dh)?;
        self.with_item(&ss, |item| Ok(item.delete()?))
    }
}

/// `f` on the only item of `items`, unlocked first.
fn only<T>(mut items: Vec<Item<'_>>, f: impl FnOnce(&Item<'_>) -> Result<T>) -> Result<T> {
    if items.len() > 1 {
        return Err(Error::Ambiguous);
    }
    let item = items.pop().ok_or(Error::NoEntry)?;
    if item.is_locked()? {
        item.unlock()?;
    }
    f(&item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_items_carry_the_attributes_keyring_3_gave_them() -> Result<()> {
        let entry = Entry::new("svc", "agent")?;
        let expected = HashMap::from([("service", "svc"), ("username", "agent"), ("target", "default"), ("application", "rust-keyring")]);
        assert_eq!(entry.attributes(), expected);
        assert_eq!(entry.search().len(), 3);
        Ok(())
    }

    /// Against a real Secret Service:
    /// `cargo test -p torno secret_store -- --ignored` in an unlocked session.
    #[test]
    #[ignore = "needs an unlocked Secret Service"]
    fn saves_reads_replaces_and_deletes() -> Result<()> {
        let entry = Entry::new("Torno test", "round-trip")?;
        entry.set_password("first")?;
        entry.set_password("second ñ")?;
        assert_eq!(entry.get_password()?, "second ñ");
        entry.delete_credential()?;
        assert!(matches!(entry.get_password(), Err(Error::NoEntry)));
        Ok(())
    }
}
