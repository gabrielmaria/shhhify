use std::{
    env,
    net::SocketAddr,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub bind: SocketAddr,
    pub data_dir: PathBuf,
    pub web_dir: PathBuf,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        let bind = env::var("SHHHHIFY_BIND")
            .unwrap_or_else(|_| "127.0.0.1:8788".to_string())
            .parse::<SocketAddr>()
            .map_err(|_| {
                "SHHHHIFY_BIND must be a socket address such as 127.0.0.1:8788".to_string()
            })?;

        let data_dir = match env::var_os("SHHHHIFY_DATA_DIR") {
            Some(value) => PathBuf::from(value),
            None => default_data_dir()?,
        };

        let web_dir = match env::var_os("SHHHHIFY_WEB_DIR") {
            Some(value) => PathBuf::from(value),
            None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist"),
        };

        Ok(Self {
            bind,
            data_dir,
            web_dir,
        })
    }
}

pub fn default_data_dir() -> Result<PathBuf, String> {
    let home = env::var_os("HOME").ok_or("HOME is not set; cannot locate the data directory")?;
    let home = PathBuf::from(home);
    #[cfg(target_os = "macos")]
    {
        Ok(home
            .join("Library")
            .join("Application Support")
            .join("Shhhhify"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local").join("share"));
        Ok(base.join("shhhhify"))
    }
}
