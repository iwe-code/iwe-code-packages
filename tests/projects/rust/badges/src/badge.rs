/// A numbered badge on a project.
pub struct Badge(pub usize);

pub trait Label {
    fn label(&self) -> String;
}

impl Label for Badge {
    fn label(&self) -> String {
        format!("B{}", self.0)
    }
}

#[cfg(feature = "accent")]
pub const ACCENT: &str = "blue";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_number() {
        assert_eq!(Badge(3).label(), "B3");
    }

    #[test]
    fn formats_another_number() {
        assert_eq!(Badge(8).label(), "B8");
    }
}
