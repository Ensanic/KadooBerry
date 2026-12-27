use gpui::WindowAppearance;
use kadooberry::{Snapshot, ThemePreference};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl From<WindowAppearance> for Theme {
    fn from(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
        }
    }
}

pub enum Event {
    AppearanceChanged(WindowAppearance),
    InterRegistered,
    BackendChanged(Result<Snapshot, String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppState {
    pub theme: Theme,
    pub inter_available: bool,
    pub backend: Option<Result<Snapshot, String>>,
}

impl AppState {
    pub fn new(appearance: WindowAppearance) -> Self {
        Self {
            theme: appearance.into(),
            inter_available: false,
            backend: None,
        }
    }

    pub fn effective_theme(&self) -> Theme {
        match self.backend.as_ref() {
            Some(Ok(snapshot)) if snapshot.theme == ThemePreference::Light => Theme::Light,
            Some(Ok(snapshot)) if snapshot.theme == ThemePreference::Dark => Theme::Dark,
            _ => self.theme,
        }
    }

    /// Report whether the visible state changed so the caller can request a frame.
    pub fn apply(&mut self, event: Event) -> bool {
        match event {
            Event::AppearanceChanged(appearance) => {
                let theme = Theme::from(appearance);
                std::mem::replace(&mut self.theme, theme) != theme
            }
            Event::InterRegistered => !std::mem::replace(&mut self.inter_available, true),
            Event::BackendChanged(result) => {
                if self.backend.as_ref() == Some(&result) {
                    return false;
                }
                self.backend = Some(result);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_events_invalidate_only_when_the_palette_changes() {
        let mut state = AppState::new(WindowAppearance::Light);

        assert!(!state.apply(Event::AppearanceChanged(WindowAppearance::VibrantLight)));
        assert!(state.apply(Event::AppearanceChanged(WindowAppearance::Dark)));
        assert_eq!(state.theme, Theme::Dark);
        assert!(!state.apply(Event::AppearanceChanged(WindowAppearance::VibrantDark)));
    }

    #[test]
    fn font_completion_is_idempotent_and_keeps_the_current_theme() {
        let mut state = AppState::new(WindowAppearance::Dark);

        assert!(!state.inter_available);
        assert!(state.apply(Event::InterRegistered));
        assert!(state.inter_available);
        assert!(!state.apply(Event::InterRegistered));
        assert_eq!(state.theme, Theme::Dark);
    }
}

#[cfg(test)]
mod backend_tests {
    use super::*;

    #[test]
    fn backend_updates_apply_saved_theme_and_deduplicate_notifications() {
        let mut state = AppState::new(WindowAppearance::Light);
        let snapshot = Snapshot {
            phase: "Disconnected".into(),
            theme: ThemePreference::Dark,
            ..Default::default()
        };
        assert!(state.apply(Event::BackendChanged(Ok(snapshot.clone()))));
        assert_eq!(state.effective_theme(), Theme::Dark);
        assert!(!state.apply(Event::BackendChanged(Ok(snapshot))));
        assert!(state.apply(Event::BackendChanged(Err("Could not read profile.".into()))));
        assert_eq!(state.effective_theme(), Theme::Light);
    }
}
