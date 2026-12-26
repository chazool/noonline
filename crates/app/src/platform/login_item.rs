//! "Launch at login" through the system's own login items list.

use objc2_service_management::{SMAppService, SMAppServiceStatus};

pub enum Status {
    Off,
    On,
    /// Registered, but switched off by the user in System Settings.
    NeedsApproval,
}

pub fn status() -> Status {
    // SAFETY: plain property access on the shared service object.
    match unsafe { SMAppService::mainAppService().status() } {
        SMAppServiceStatus::Enabled => Status::On,
        SMAppServiceStatus::RequiresApproval => Status::NeedsApproval,
        _ => Status::Off,
    }
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    // SAFETY: both calls report failure through their error result.
    let result = unsafe {
        let service = SMAppService::mainAppService();
        if enabled { service.registerAndReturnError() } else { service.unregisterAndReturnError() }
    };
    result.map_err(|e| {
        tracing::warn!("login item change failed with code {}", e.code());
        e.localizedDescription().to_string()
    })
}

pub fn open_system_settings() {
    // SAFETY: takes no arguments and returns nothing.
    unsafe { SMAppService::openSystemSettingsLoginItems() };
}
