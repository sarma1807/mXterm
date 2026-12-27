//! The identity of this build, from `app.properties`.

/// Executable, launcher and icon name (`APP_COMPILE_NAME`).
pub const COMPILE_NAME: &str = env!("APP_COMPILE_NAME");
pub const DISPLAY_NAME: &str = env!("APP_DISPLAY_NAME");
pub const VERSION: &str = env!("APP_VERSION");
pub const VERSION_DATE: &str = env!("APP_VERSION_DATE");
pub const URL: &str = env!("APP_URL");

/// Permanent: names the settings folder, launcher entry and keyring item, so a
/// renamed build still finds its settings and passwords.
pub const APP_ID: &str = env!("APP_ID");
pub const AUTHOR: &str = "oramad";
