mod badge;

pub use badge::{Badge, Label};

pub const BADGE_LABEL: &str = include_str!("../assets/badge.txt");
pub const BADGE_ICON: &[u8] = include_bytes!(r#"../assets/badge.svg"#);

#[cfg(feature = "accent")]
pub fn accent_name() -> &'static str {
    badge::ACCENT
}

#[cfg(not(feature = "accent"))]
pub fn accent_name() -> &'static str {
    "plain"
}

#[macro_export]
macro_rules! twice {
    ($value:expr) => {
        $value + $value
    };
}
