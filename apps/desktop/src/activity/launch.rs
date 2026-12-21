use crate::BoxApp;
use box_core::activity::SCHEME;
use rune::{AppHandle, task::block_on};
use rune_objc::{NSString, app_kit::NSWorkspace, foundation::NSURL};

pub const T3_CODE: &str = "com.t3tools.t3code";

pub trait Launcher: Send + Sync {
    fn handler(&self) -> Option<String>;
    fn open(&self, route: &str) -> bool;
}

impl Launcher for AppHandle<BoxApp> {
    fn handler(&self) -> Option<String> {
        block_on(self.url_scheme_status(SCHEME)).ok()?.handler?.id
    }

    fn open(&self, route: &str) -> bool {
        NSURL::with_string(&NSString::from_str(route))
            .is_some_and(|url| NSWorkspace::shared_workspace().open_url(&url))
    }
}

impl Launcher for () {
    fn handler(&self) -> Option<String> {
        None
    }

    fn open(&self, _: &str) -> bool {
        false
    }
}
