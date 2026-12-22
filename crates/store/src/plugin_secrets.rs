use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type Secrets = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Clone)]
pub struct PluginSecretsStore {
    path: PathBuf,
    lock: Arc<Mutex<()>>,
}

pub fn valid_secret_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl PluginSecretsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock: Arc::default(),
        }
    }

    pub fn names(&self, plugin_id: &str) -> io::Result<Vec<String>> {
        Ok(self.values(plugin_id)?.into_keys().collect())
    }

    pub fn values(&self, plugin_id: &str) -> io::Result<BTreeMap<String, String>> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        Ok(self.read()?.remove(plugin_id).unwrap_or_default())
    }

    pub fn update(
        &self,
        plugin_id: &str,
        set: &BTreeMap<String, String>,
        remove: &[String],
    ) -> io::Result<()> {
        if let Some(name) = set.keys().chain(remove).find(|n| !valid_secret_name(n)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{name} is not a valid variable name"),
            ));
        }
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = self.read()?;
        let entry = all.entry(plugin_id.to_string()).or_default();
        entry.extend(set.clone());
        entry.retain(|name, _| !remove.contains(name));
        if entry.is_empty() {
            all.remove(plugin_id);
        }
        self.write(&all)
    }

    fn read(&self) -> io::Result<Secrets> {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Secrets::new()),
            Err(error) => Err(error),
        }
    }

    fn write(&self, secrets: &Secrets) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = self
            .path
            .with_extension(format!("tmp.{}", std::process::id()));
        std::fs::write(&temporary, serde_json::to_vec_pretty(secrets)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&temporary, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn secrets_are_per_plugin_atomic_and_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugin-secrets.json");
        let store = PluginSecretsStore::new(&path);
        assert!(store.names("a").unwrap().is_empty());
        store
            .update("a", &map(&[("TOKEN", "x"), ("B", "y")]), &[])
            .unwrap();
        store.update("b", &map(&[("TOKEN", "z")]), &[]).unwrap();
        store.update("a", &map(&[]), &["B".to_string()]).unwrap();
        assert_eq!(store.names("a").unwrap(), ["TOKEN"]);
        assert_eq!(store.values("b").unwrap()["TOKEN"], "z");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_corrupt_file_is_an_error_not_an_empty_store() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.json");
        std::fs::write(&path, "{not json").unwrap();
        let store = PluginSecretsStore::new(&path);
        assert_eq!(
            store.names("a").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(store.update("a", &map(&[("OK", "1")]), &[]).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json");
    }

    #[test]
    fn a_bad_name_is_refused_and_nothing_changes() {
        let dir = tempfile::tempdir().unwrap();
        let store = PluginSecretsStore::new(dir.path().join("s.json"));
        store.update("a", &map(&[("OK", "1")]), &[]).unwrap();
        let error = store
            .update("a", &map(&[("NEW", "2"), ("1bad", "3")]), &[])
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(store.names("a").unwrap(), ["OK"]);
    }
}
