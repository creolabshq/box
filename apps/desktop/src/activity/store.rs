use super::{
    Server, http,
    oauth::{self, Grant},
};
use rune_json::{json, to_vec};
use security_framework::os::macos::keychain::SecKeychain;
use std::sync::{Arc, Mutex};

static KEYCHAIN: Mutex<()> = Mutex::new(());

pub enum Interaction {
    Silent,
    UserInitiated,
}

pub trait Credentials: Send + Sync {
    fn read(&self, service: &str) -> Result<Option<Vec<u8>>, ()>;
    fn write(&self, service: &str, value: Option<&[u8]>) -> Result<(), ()>;
}

#[derive(Clone)]
pub struct Store {
    pub name: &'static str,
    pub service: &'static str,
    pub credentials: Arc<dyn Credentials>,
}

pub enum Access {
    None,
    Reconnect(Server),
    Active(Grant),
}

pub enum LoadError {
    Locked,
    CleanupPending,
}

impl From<()> for LoadError {
    fn from(_: ()) -> Self {
        Self::Locked
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Removal {
    Disconnect,
    Reconnect,
}

impl Store {
    pub fn load(
        &self,
        pending: Option<Removal>,
        now: i64,
        interaction: Interaction,
    ) -> Result<Access, LoadError> {
        let _lock = KEYCHAIN.lock().map_err(|_| ())?;
        let _silent = if matches!(interaction, Interaction::Silent)
            && SecKeychain::user_interaction_allowed().map_err(|_| ())?
        {
            Some(SecKeychain::disable_user_interaction().map_err(|_| ())?)
        } else {
            None
        };
        if pending == Some(Removal::Disconnect) {
            self.credentials.write(self.service, None)?;
            return Ok(Access::None);
        }
        let Some(bytes) = self.credentials.read(self.service)? else {
            return Ok(Access::None);
        };
        let record = http::decode(&bytes).ok_or(())?;
        let server = Server::parse(record["server"].as_str().ok_or(())?).ok_or(())?;
        if record.get("token").is_none() {
            return Ok(Access::Reconnect(server));
        }
        let expires = record["expires"].as_u64().unwrap_or(0);
        let token = record["token"].as_str().unwrap_or_default();
        if pending == Some(Removal::Reconnect)
            || oauth::expiry_ms(expires) <= now
            || !oauth::bearer(token)
        {
            let value = to_vec(&json!({"server": server.address()})).map_err(|_| ())?;
            self.credentials
                .write(self.service, Some(&value))
                .map_err(|_| LoadError::CleanupPending)?;
            return Ok(Access::Reconnect(server));
        }
        let revoke = server
            .endpoint(record["revoke"].as_str().ok_or(())?)
            .ok_or(())?;
        Ok(Access::Active(Grant {
            server,
            revoke,
            expires,
            token: token.to_owned(),
        }))
    }

    pub fn save(&self, grant: &Grant) -> Result<(), ()> {
        let _lock = KEYCHAIN.lock().map_err(|_| ())?;
        let record = json!({
            "server": grant.server.address(),
            "token": &grant.token,
            "expires": grant.expires,
            "revoke": &grant.revoke
        });
        self.credentials
            .write(self.service, Some(&to_vec(&record).map_err(|_| ())?))
    }
}

pub struct Keychain;

#[cfg(target_os = "macos")]
impl Credentials for Keychain {
    fn read(&self, service: &str) -> Result<Option<Vec<u8>>, ()> {
        use security_framework::passwords::generic_password;
        match generic_password(options(service)) {
            Ok(data) => Ok(Some(data)),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
            Err(_) => Err(()),
        }
    }

    fn write(&self, service: &str, value: Option<&[u8]>) -> Result<(), ()> {
        use security_framework::passwords::{
            delete_generic_password_options, set_generic_password_options,
        };
        if let Some(value) = value {
            return set_generic_password_options(value, options(service)).map_err(|_| ());
        }
        match delete_generic_password_options(options(service)) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == ITEM_NOT_FOUND => Ok(()),
            Err(_) => Err(()),
        }
    }
}

#[cfg(target_os = "macos")]
const ITEM_NOT_FOUND: i32 = -25300;

#[cfg(target_os = "macos")]
fn options(service: &str) -> security_framework::passwords::PasswordOptions {
    let mut options =
        security_framework::passwords::PasswordOptions::new_generic_password(service, "T3 Code");
    options.set_access_synchronized(Some(false));
    options
}
