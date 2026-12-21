use super::BoxApp;
use box_core::activity::{DEFAULT_DAYS, Inactive};
use rune::{TextEdit, Tx, prefs::Prefs};
use std::num::NonZeroU64;

const KEY: &str = "inactiveMainThreads";

#[derive(Default)]
pub struct InactiveThreads {
    pub filter: Inactive,
    pub editing: Option<Inactive>,
    pub days: TextEdit,
    pub invalid: bool,
    pub unsaved: bool,
}

fn duration(value: &str) -> Option<(Inactive, &str)> {
    let digits = value.trim_start_matches('0');
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let days = digits.parse().unwrap_or(NonZeroU64::MAX);
    Some((Inactive::ShowFor(days), digits))
}

impl InactiveThreads {
    pub fn load(prefs: &Prefs) -> Self {
        let filter = match prefs.get::<String>(KEY).as_deref() {
            Some("hide") => Inactive::Hide,
            Some("always") => Inactive::AlwaysShow,
            Some(value) => duration(value)
                .map(|(filter, _)| filter)
                .unwrap_or_default(),
            None => Inactive::default(),
        };
        Self {
            filter,
            ..Self::default()
        }
    }
}

impl BoxApp {
    pub fn edit_inactive(&mut self, tx: &mut Tx) {
        let setting = &mut self.activity.inactive;
        let days = self
            .activity
            .prefs
            .get::<String>(KEY)
            .filter(|value| duration(value).is_some())
            .unwrap_or_else(|| DEFAULT_DAYS.to_string());
        setting.days = TextEdit::new(days);
        setting.invalid = false;
        setting.editing = Some(setting.filter);
        let key = match setting.filter {
            Inactive::Hide => "hide",
            Inactive::ShowFor(_) => "show-for",
            Inactive::AlwaysShow => "always",
        };
        tx.focus(key, tx.focus_visible());
    }

    pub fn close_inactive(&mut self, _: &mut Tx) {
        self.activity.inactive.editing = None;
        self.activity.inactive.days = TextEdit::default();
    }

    pub fn save_inactive(&mut self, tx: &mut Tx) {
        let setting = &mut self.activity.inactive;
        let Some(choice) = setting.editing else {
            return;
        };
        let (filter, value) = match choice {
            Inactive::Hide => (choice, "hide"),
            Inactive::AlwaysShow => (choice, "always"),
            Inactive::ShowFor(_) => {
                let Some(valid) = duration(&setting.days.text) else {
                    setting.invalid = true;
                    tx.focus("input", true);
                    return;
                };
                valid
            }
        };
        let prefs = &mut self.activity.prefs;
        setting.unsaved = prefs.set(KEY, value).is_err() || !prefs.is_persistent();
        setting.filter = filter;
        self.close_inactive(tx);
        tx.focus("inactive", tx.focus_visible());
        tx.instant();
    }
}
