pub trait Catalog {
    type Item<'a>
    where
        Self: 'a;
    fn current(&self) -> Self::Item<'_>;
}
pub struct Entry(pub String);
impl Catalog for Entry {
    type Item<'a> = &'a str;
    fn current(&self) -> Self::Item<'_> {
        &self.0
    }
}
