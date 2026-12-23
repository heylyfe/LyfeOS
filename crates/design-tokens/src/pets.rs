//! The pixel pets: 16 by 16 pictures, two for each pet. The drawings live
//! once, in the agent panel's `pets.luau`, with their colours in its
//! `sprite.luau`; this reads both, so every app shows the same pets.

use crate::Rgb;
use std::sync::OnceLock;

const DRAWINGS: &str = include_str!("../../../apps/tern-agents/pets.luau");
const COLOURS: &str = include_str!("../../../apps/tern-agents/sprite.luau");

/// A pet is this many pixels wide and high.
pub const SIZE: usize = 16;
/// Who comes along until the person picks someone else.
pub const DEFAULT: &str = "sunset";
/// The choice that means no pet.
pub const NONE: &str = "none";

type Picture = Vec<Option<Rgb>>;

#[derive(Debug, PartialEq, Eq)]
pub struct Pet {
    /// Kept in settings files, so it never changes.
    pub id: &'static str,
    /// Such as "Mochi the cat".
    pub name: &'static str,
    pictures: [Picture; 2],
}

impl Pet {
    /// The colour at `x`, `y`, or `None` where the pet is see-through.
    /// `moving` picks the second picture.
    pub fn pixel(&self, moving: bool, x: usize, y: usize) -> Option<Rgb> {
        self.pictures[usize::from(moving)][y * SIZE + x]
    }
}

/// Every pet, in the order to show them: the default first.
pub fn all() -> &'static [Pet] {
    static PETS: OnceLock<Vec<Pet>> = OnceLock::new();
    PETS.get_or_init(|| {
        let mut pets = read().expect("the built-in pets are well formed");
        pets.sort_by_key(|pet| pet.id != DEFAULT);
        pets
    })
}

pub fn find(id: &str) -> Option<&'static Pet> {
    all().iter().find(|pet| pet.id == id)
}

fn read() -> Option<Vec<Pet>> {
    // `{ "0", "Ink", "#2b2a33" },`
    let colour = |letter: char| {
        let line = COLOURS
            .lines()
            .find(|line| line.trim().starts_with(&format!("{{ \"{letter}\",")))?;
        Rgb::from_hex(line.split('"').nth(5)?).ok()
    };
    // `pet("cat", "Mochi the cat", [[`, then both pictures side by side.
    DRAWINGS
        .split("\tpet(\"")
        .skip(1)
        .map(|text| {
            let (head, rest) = text.split_once("[[")?;
            let rows: Vec<&str> = rest.split_once("]]")?.0.split_whitespace().collect();
            let picture = |side: usize| -> Option<Picture> {
                let rows = rows.iter().skip(side).step_by(2);
                rows.flat_map(|row| row.chars())
                    .map(|letter| match letter {
                        '.' => Some(None),
                        _ => colour(letter).map(Some),
                    })
                    .collect::<Option<Picture>>()
                    .filter(|pixels| pixels.len() == SIZE * SIZE)
            };
            let mut words = head.split('"');
            Some(Pet {
                id: words.next()?,
                name: words.nth(1)?,
                pictures: [picture(0)?, picture(1)?],
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pet_is_read() {
        assert_eq!(all().len(), DRAWINGS.matches("]]),").count());
        assert!(all()[0].id == DEFAULT && find(NONE).is_none());
        let cat = find("cat").unwrap();
        assert_eq!(cat.name, "Mochi the cat");
        assert_eq!(cat.pixel(false, 0, 0), None);
        assert_eq!(cat.pixel(false, 2, 1), Rgb::from_hex("#2b2a33").ok());
        for (n, pet) in all().iter().enumerate() {
            assert_ne!(pet.pictures[0], pet.pictures[1], "{}", pet.id);
            assert!(all()[..n].iter().all(|other| other.id != pet.id));
        }
    }
}
