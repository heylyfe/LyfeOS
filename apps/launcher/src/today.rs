use crate::Item;

pub trait TodayProvider {
    fn today(&mut self) -> Vec<Item>;
}
