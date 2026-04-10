use std::time::Duration;

pub const CHECK_DISCONNECTION_DURATION: Duration = Duration::from_secs(5);
pub const DISCONNECTION_DURATION: Duration = Duration::from_secs(30);
pub const PING_DURATION: Duration = Duration::from_secs(10);

pub const PING_PKG: &'static str = "PING";
pub const PONG_PKG: &'static str = "PONG";
pub const LOGIN_PKG: &'static str = "LOGIN";
pub const MSG_PKG: &'static str = "MSG";

pub fn is_pong_pkg(pkg: &String) -> bool {
    return pkg == PONG_PKG;
}

pub fn is_ping_pkg(pkg: &String) -> bool {
    return pkg == PING_PKG;
}

pub fn unwrap_pkg<'a>(pkg_type: &'static str, pkg: &'a str) -> Option<&'a str> {
    let prefix = format!("{}:", pkg_type);
    pkg.strip_prefix(&prefix)
}

pub fn wrap_pkg(pkg_type: &'static str, msg: &str) -> String {
    format!("{}:{}", pkg_type, msg)
}
