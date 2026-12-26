//! Alerts and file panels.

use std::path::PathBuf;

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSAppearance, NSModalResponseOK, NSOpenPanel,
    NSSavePanel,
};
use objc2_foundation::NSString;

pub struct Dialogs<'a> {
    pub mtm: MainThreadMarker,
    pub appearance: Option<&'a NSAppearance>,
}

impl Dialogs<'_> {
    fn alert(&self, title: &str, message: &str, style: NSAlertStyle) -> objc2::rc::Retained<NSAlert> {
        super::activate(self.mtm);
        let alert = NSAlert::new(self.mtm);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        alert.setAlertStyle(style);
        set_appearance(&alert.window(), self.appearance);
        alert
    }

    pub fn show_error(&self, title: &str, message: &str) {
        self.alert(title, message, NSAlertStyle::Warning).runModal();
    }

    pub fn confirm(&self, title: &str, message: &str, action: &str) -> bool {
        let alert = self.alert(title, message, NSAlertStyle::Warning);
        alert.addButtonWithTitle(&NSString::from_str(action)).setHasDestructiveAction(true);
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        alert.runModal() == NSAlertFirstButtonReturn
    }

    pub fn choose_file_to_open(&self) -> Option<PathBuf> {
        super::activate(self.mtm);
        let panel = NSOpenPanel::openPanel(self.mtm);
        set_appearance(&panel, self.appearance);
        panel.setMessage(Some(&NSString::from_str("Choose a Noonline configuration file.")));
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        (panel.runModal() == NSModalResponseOK).then(|| panel.URL()?.to_file_path()).flatten()
    }

    pub fn choose_file_to_save(&self, name: &str) -> Option<PathBuf> {
        super::activate(self.mtm);
        let panel = NSSavePanel::savePanel(self.mtm);
        set_appearance(&panel, self.appearance);
        panel.setNameFieldStringValue(&NSString::from_str(name));
        (panel.runModal() == NSModalResponseOK).then(|| panel.URL()?.to_file_path()).flatten()
    }
}

pub fn set_appearance(window: &objc2_app_kit::NSWindow, appearance: Option<&NSAppearance>) {
    use objc2_app_kit::NSAppearanceCustomization;
    window.setAppearance(appearance);
}
