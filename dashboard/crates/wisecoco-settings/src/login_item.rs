use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginItemState {
    Loading,
    Enabled,
    NotRegistered,
    RequiresApproval,
    Unavailable,
}

pub fn parse_state(raw: &str) -> LoginItemState {
    match raw.trim() {
        "enabled" => LoginItemState::Enabled,
        "not_registered" => LoginItemState::NotRegistered,
        "requires_approval" => LoginItemState::RequiresApproval,
        "unavailable" => LoginItemState::Unavailable,
        _ => LoginItemState::Unavailable,
    }
}

fn is_app_bundle_executable(path: &Path) -> bool {
    let Some(macos_dir) = path.parent() else {
        return false;
    };
    if macos_dir.file_name().and_then(|n| n.to_str()) != Some("MacOS") {
        return false;
    }
    let Some(contents_dir) = macos_dir.parent() else {
        return false;
    };
    if contents_dir.file_name().and_then(|n| n.to_str()) != Some("Contents") {
        return false;
    }
    let Some(app_dir) = contents_dir.parent() else {
        return false;
    };
    app_dir.extension().and_then(|e| e.to_str()) == Some("app")
}

pub fn find_app_executable() -> Option<PathBuf> {
    if let Some(env_path) = std::env::var_os("WISECOCO_APP_EXECUTABLE") {
        let p = PathBuf::from(env_path);
        if p.exists() && is_app_bundle_executable(&p) {
            return Some(p);
        }
    }

    let current = std::env::current_exe().ok()?;
    let candidate = current.parent()?.join("WisecocoBar");
    if candidate.exists() && is_app_bundle_executable(&candidate) {
        return Some(candidate);
    }
    None
}

fn run_login_item_command(subcmd: &str) -> Result<LoginItemState, String> {
    let Some(exe) = find_app_executable() else {
        return Ok(LoginItemState::Unavailable);
    };

    let output = Command::new(&exe)
        .args(["--login-item", subcmd])
        .output()
        .map_err(|e| format!("실행 실패 ({}): {e}", exe.display()))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        Ok(parse_state(&stdout))
    } else {
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("종료 코드 {}", output.status)
        };
        Err(detail)
    }
}

pub fn query_status() -> Result<LoginItemState, String> {
    run_login_item_command("status")
}

pub fn set_enabled(enabled: bool) -> Result<LoginItemState, String> {
    let subcmd = if enabled { "enable" } else { "disable" };
    run_login_item_command(subcmd)
}

pub fn open_login_items_settings() {
    let _ = Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_states() {
        assert_eq!(parse_state("enabled\n"), LoginItemState::Enabled);
        assert_eq!(parse_state("not_registered"), LoginItemState::NotRegistered);
        assert_eq!(
            parse_state("  requires_approval  "),
            LoginItemState::RequiresApproval
        );
        assert_eq!(parse_state("unavailable"), LoginItemState::Unavailable);
        assert_eq!(parse_state("unknown"), LoginItemState::Unavailable);
        assert_eq!(parse_state(""), LoginItemState::Unavailable);
    }

    #[test]
    fn detects_app_bundle_executable() {
        assert!(is_app_bundle_executable(Path::new(
            "/Applications/WisecocoBar.app/Contents/MacOS/WisecocoBar"
        )));
        assert!(is_app_bundle_executable(Path::new(
            "/Users/dev/dist/WisecocoBar.app/Contents/MacOS/WisecocoBar"
        )));
        assert!(!is_app_bundle_executable(Path::new(
            "/Users/dev/macos/.build/release/WisecocoBar"
        )));
        assert!(!is_app_bundle_executable(Path::new("/usr/local/bin/WisecocoBar")));
        assert!(!is_app_bundle_executable(Path::new(
            "/Applications/WisecocoBar/Contents/MacOS/WisecocoBar"
        )));
    }
}
