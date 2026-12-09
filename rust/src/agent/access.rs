use axum::http::HeaderMap;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
    time::Instant,
};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct FileConfig {
    clients: Vec<Key>,
    allowed_hosts: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Key {
    id: String,
    sha256: String,
}
#[derive(Clone)]
pub struct Access {
    pub(super) clients: Arc<HashMap<String, Arc<Client>>>,
    pub(super) hosts: Arc<HashSet<String>>,
}
pub(super) struct Client {
    pub id: String,
    usage: Mutex<Usage>,
    active: Arc<Semaphore>,
    ingress: Arc<Semaphore>,
}
struct Usage {
    since: Instant,
    http: u8,
    actions: u8,
}
impl Access {
    pub fn load(path: &Path) -> Result<Self, &'static str> {
        let meta =
            std::fs::metadata(path).map_err(|_| "Private agent configuration unavailable")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err("Private agent configuration permissions are too broad");
            }
        }
        if !meta.is_file() || meta.len() > 16384 {
            return Err("Invalid private agent configuration");
        }
        Self::parse(&std::fs::read(path).map_err(|_| "Private agent configuration unavailable")?)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        let config: FileConfig =
            serde_json::from_slice(bytes).map_err(|_| "Invalid private agent configuration")?;
        if config.clients.is_empty()
            || config.clients.len() > 16
            || config.allowed_hosts.is_empty()
            || config.allowed_hosts.len() > 8
        {
            return Err("Invalid private agent configuration");
        }
        let mut clients = HashMap::new();
        let mut ids = HashSet::new();
        let mut hosts = HashSet::new();
        for key in config.clients {
            if key.id.is_empty()
                || key.id.len() > 32
                || !key
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                || key.sha256.len() != 64
                || !key
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                || !ids.insert(key.id.clone())
            {
                return Err("Invalid private agent configuration");
            }
            let value = Arc::new(Client {
                id: key.id,
                usage: Mutex::new(Usage {
                    since: Instant::now(),
                    http: 0,
                    actions: 0,
                }),
                active: Arc::new(Semaphore::new(2)),
                ingress: Arc::new(Semaphore::new(8)),
            });
            if clients.insert(key.sha256, value).is_some() {
                return Err("Invalid private agent configuration");
            }
        }
        for host in config.allowed_hosts {
            if host.is_empty()
                || host.len() > 100
                || !host
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".:-".contains(&b))
                || !host.contains(':')
                || !hosts.insert(host)
            {
                return Err("Invalid private agent configuration");
            }
        }
        Ok(Self {
            clients: Arc::new(clients),
            hosts: Arc::new(hosts),
        })
    }
    pub(super) fn authenticate(&self, headers: &HeaderMap) -> Option<Arc<Client>> {
        let mut auth = headers.get_all(axum::http::header::AUTHORIZATION).iter();
        let token = auth.next()?.to_str().ok()?.strip_prefix("Bearer ")?;
        if auth.next().is_some()
            || token.len() != 64
            || !token.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        self.clients
            .get(&crate::domain::sha256(token.as_bytes()))
            .cloned()
    }
}
impl Client {
    pub(super) async fn http(&self) -> Result<OwnedSemaphorePermit, &'static str> {
        let mut u = self.usage.lock().await;
        u.reset();
        if u.http >= 60 {
            return Err("AGENT_RATE_LIMITED");
        }
        let permit = self
            .ingress
            .clone()
            .try_acquire_owned()
            .map_err(|_| "AGENT_HTTP_BUSY")?;
        u.http += 1;
        Ok(permit)
    }
    pub(super) async fn action(&self) -> Result<OwnedSemaphorePermit, &'static str> {
        let mut u = self.usage.lock().await;
        u.reset();
        if u.actions >= 6 {
            return Err("AGENT_RATE_LIMITED");
        }
        let permit = self
            .active
            .clone()
            .try_acquire_owned()
            .map_err(|_| "AGENT_BUSY")?;
        u.actions += 1;
        Ok(permit)
    }
}
impl Usage {
    fn reset(&mut self) {
        if self.since.elapsed().as_secs() >= 60 {
            *self = Self {
                since: Instant::now(),
                http: 0,
                actions: 0,
            };
        }
    }
}
