mod model;
pub use model::{Catalog, Entry};
pub fn borrowed<T: Catalog>(item: &T) -> T::Item<'_> {
    item.current()
}
pub fn build() -> Entry {
    Entry(String::from("ready"))
}
