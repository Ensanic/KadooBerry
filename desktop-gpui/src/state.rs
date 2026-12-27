use gpui::WindowAppearance;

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppState {
    pub theme: Theme,
    pub inter_available: bool,
}

impl AppState {
    pub fn new(appearance: WindowAppearance) -> Self {
        Self {
            theme: appearance.into(),
            inter_available: false,
        }
    }

    /// Report whether the visible state changed so the caller can request a frame.
    pub fn apply(&mut self, event: Event) -> bool {
        let before = *self;
        match event {
            Event::AppearanceChanged(appearance) => self.theme = appearance.into(),
            Event::InterRegistered => self.inter_available = true,
        }
        *self != before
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
