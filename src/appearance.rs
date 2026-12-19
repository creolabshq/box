use crate::{BoxApp, Page};
use rune::{ColorScheme, MenuItem, MessageDialog, prefs::Prefs};

const CHOICES: [(&str, ColorScheme); 3] = [
    ("System", ColorScheme::System),
    ("Light", ColorScheme::Light),
    ("Dark", ColorScheme::Dark),
];

pub struct Appearance {
    pub choice: ColorScheme,
    prefs: Prefs,
}

impl Default for Appearance {
    fn default() -> Self {
        Self::load(Prefs::memory())
    }
}

impl Appearance {
    pub fn load(prefs: Prefs) -> Self {
        let saved = prefs.get::<String>("appearance");
        let choice = CHOICES
            .into_iter()
            .find_map(|(name, choice)| (Some(name) == saved.as_deref()).then_some(choice))
            .unwrap_or_default();
        Self { choice, prefs }
    }
}

impl BoxApp {
    pub fn view_menu(&self) -> [MenuItem<Self>; 2] {
        let choices = CHOICES.map(|(name, choice)| {
            MenuItem::with_action(name, move |app: &mut Self, tx| {
                app.appearance.choice = choice;
                tx.instant();
                let prefs = &mut app.appearance.prefs;
                let saved = prefs.set("appearance", name).is_ok() && prefs.is_persistent();
                if let Some(handle) = &app.handle {
                    // The window inherits the app scheme so native menus and chrome agree.
                    handle.set_color_scheme(choice);
                    app.refresh_menu();
                    if !saved {
                        MessageDialog::warning("Box couldn’t save the appearance.")
                            .detail("Your choice will apply until you quit Box.")
                            .show();
                    }
                }
            })
            .checked(choice == self.appearance.choice)
        });
        [
            MenuItem::new("Toggle Tools Drawer", |app: &mut Self, tx| {
                app.toggle_drawer(tx, true)
            })
            .key_equivalent("mod+b".parse().unwrap())
            .enabled(self.page == Page::Base64)
            .menu("View"),
            MenuItem::submenu("Appearance", choices).menu("View"),
        ]
    }

    pub fn refresh_menu(&self) {
        if let Some(handle) = &self.handle
            && let Err(error) = handle.set_menu(self.view_menu())
        {
            eprintln!("Couldn’t update the View menu: {error}");
        }
    }
}
