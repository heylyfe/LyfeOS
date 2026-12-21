use crate::color::Color;
use design_tokens::TokenSet;
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct GplError(pub String);

impl fmt::Display for GplError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for GplError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteColor {
    pub color: Color,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    pub name: String,
    pub columns: u32,
    pub colors: Vec<PaletteColor>,
}

impl Default for Palette {
    fn default() -> Self {
        let tokens = TokenSet::embedded();
        let colors = [
            "cobalt",
            "sky",
            "paper",
            "lilac",
            "ink",
            "sakura",
            "lavender",
            "mint",
            "peach",
            "butter",
            "periwinkle",
            "slate",
            "rose",
        ]
        .into_iter()
        .filter_map(|name| {
            tokens.palette_color(name).ok().map(|rgb| PaletteColor {
                color: Color::rgb(rgb.r, rgb.g, rgb.b),
                name: name.to_owned(),
            })
        })
        .collect();
        Self {
            name: "Sketch".to_owned(),
            columns: 4,
            colors,
        }
    }
}

impl Palette {
    pub fn parse_gpl(input: &str) -> Result<Self, GplError> {
        if input.len() > 1024 * 1024 {
            return Err(GplError("GPL palette exceeds 1 MiB".to_owned()));
        }
        let mut lines = input.lines();
        if lines.next().map(str::trim) != Some("GIMP Palette") {
            return Err(GplError("missing GIMP Palette header".to_owned()));
        }
        let mut name = "Imported".to_owned();
        let mut columns = 0;
        let mut colors = Vec::new();
        for line in lines {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(value) = line.strip_prefix("Name:") {
                name = clean_name(value.trim());
                continue;
            }
            if let Some(value) = line.strip_prefix("Columns:") {
                columns = value
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|columns| *columns <= 256)
                    .ok_or_else(|| GplError("invalid GPL column count".to_owned()))?;
                continue;
            }
            if colors.len() >= 4096 {
                return Err(GplError("GPL palette exceeds 4096 colours".to_owned()));
            }
            let mut parts = line.split_whitespace();
            let red = parse_channel(parts.next())?;
            let green = parse_channel(parts.next())?;
            let blue = parse_channel(parts.next())?;
            let colour_name = parts.collect::<Vec<_>>().join(" ");
            colors.push(PaletteColor {
                color: Color::rgb(red, green, blue),
                name: colour_name,
            });
        }
        Ok(Self {
            name,
            columns,
            colors,
        })
    }

    pub fn to_gpl(&self) -> Result<String, GplError> {
        if self.name.is_empty()
            || self.name.chars().count() > 256
            || self.colors.len() > 4096
            || self.columns > 256
        {
            return Err(GplError("invalid GPL palette metadata".to_owned()));
        }
        let mut output = format!(
            "GIMP Palette\nName: {}\nColumns: {}\n#\n",
            clean_name(&self.name),
            self.columns
        );
        for entry in &self.colors {
            output.push_str(&format!(
                "{} {} {}",
                entry.color.r, entry.color.g, entry.color.b
            ));
            if !entry.name.is_empty() {
                output.push(' ');
                output.push_str(&clean_name(&entry.name));
            }
            output.push('\n');
        }
        Ok(output)
    }

    pub fn load(path: &Path) -> Result<Self, GplError> {
        let metadata = fs::metadata(path).map_err(|error| GplError(error.to_string()))?;
        if metadata.len() > 1024 * 1024 {
            return Err(GplError("GPL palette exceeds 1 MiB".to_owned()));
        }
        let input = fs::read_to_string(path).map_err(|error| GplError(error.to_string()))?;
        Self::parse_gpl(&input)
    }

    pub fn save(&self, path: &Path) -> Result<(), GplError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| GplError(error.to_string()))?;
        }
        fs::write(path, self.to_gpl()?).map_err(|error| GplError(error.to_string()))
    }
}

fn parse_channel(value: Option<&str>) -> Result<u8, GplError> {
    value
        .ok_or_else(|| GplError("GPL colour row has fewer than three channels".to_owned()))?
        .parse::<u8>()
        .map_err(|_| GplError("GPL colour channels must be integers from 0 to 255".to_owned()))
}

fn clean_name(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpl_round_trip_preserves_colours_names_and_metadata() {
        let palette = Palette {
            name: "Marie's inks".to_owned(),
            columns: 3,
            colors: vec![
                PaletteColor {
                    color: Color::rgb(24, 69, 245),
                    name: "Cobalt accent".to_owned(),
                },
                PaletteColor {
                    color: Color::rgb(23, 23, 27),
                    name: String::new(),
                },
            ],
        };
        let encoded = palette.to_gpl().unwrap();
        assert!(encoded.starts_with("GIMP Palette\nName: Marie's inks\nColumns: 3\n"));
        assert_eq!(Palette::parse_gpl(&encoded).unwrap(), palette);
    }

    #[test]
    fn default_palette_uses_design_tokens() {
        let palette = Palette::default();
        assert_eq!(palette.colors[0].color, Color::rgb(24, 69, 245));
        assert_eq!(palette.colors[0].name, "cobalt");
    }

    #[test]
    fn invalid_gpl_is_rejected() {
        assert!(Palette::parse_gpl("not a palette").is_err());
        assert!(Palette::parse_gpl("GIMP Palette\n300 0 0\n").is_err());
        assert!(Palette::parse_gpl("GIMP Palette\n1 2\n").is_err());
    }
}
