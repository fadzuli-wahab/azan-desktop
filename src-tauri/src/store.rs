//! Microsoft Store (MSIX) support.
//!
//! A Store install runs as a packaged app. There, the registry "Run" key used by
//! the autostart plugin is virtualised and does nothing, so start-at-login uses
//! the package's StartupTask (declared in AppxManifest.xml) instead. Outside a
//! package every function here falls back to the normal behaviour.

#[cfg(windows)]
mod imp {
    use windows::core::HSTRING;
    use windows::ApplicationModel::Activation::ActivationKind;
    use windows::ApplicationModel::{AppInstance, Package, StartupTask, StartupTaskState};

    pub const TASK_ID: &str = "AzanStartup";

    pub fn is_packaged() -> bool {
        Package::Current().is_ok()
    }

    pub fn launched_at_login() -> bool {
        AppInstance::GetActivatedEventArgs()
            .and_then(|a| a.Kind())
            .map(|k| k == ActivationKind::StartupTask)
            .unwrap_or(false)
    }

    fn task() -> windows::core::Result<StartupTask> {
        StartupTask::GetAsync(&HSTRING::from(TASK_ID))?.get()
    }

    pub fn startup_enabled() -> bool {
        task()
            .and_then(|t| t.State())
            .map(|s| s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy)
            .unwrap_or(false)
    }

    pub fn set_startup(on: bool) -> Result<bool, String> {
        let t = task().map_err(|e| e.to_string())?;
        if on {
            let s = t.RequestEnableAsync().and_then(|op| op.get()).map_err(|e| e.to_string())?;
            Ok(s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy)
        } else {
            t.Disable().map_err(|e| e.to_string())?;
            Ok(false)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_packaged() -> bool {
        false
    }
    pub fn launched_at_login() -> bool {
        false
    }
    pub fn startup_enabled() -> bool {
        false
    }
    pub fn set_startup(_on: bool) -> Result<bool, String> {
        Err("not packaged".into())
    }
}

pub use imp::*;
