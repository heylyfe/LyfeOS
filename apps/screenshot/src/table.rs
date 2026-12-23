//! Puts recognised words back in rows and columns, so that a table in a
//! picture pastes as a table.

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Word {
    fn right(&self) -> f32 {
        self.left + self.width
    }

    fn middle(&self) -> f32 {
        self.top + self.height / 2.0
    }
}

/// Words that stand close together, as one cell.
struct Cell {
    text: String,
    left: f32,
    right: f32,
}

impl Cell {
    fn overlap(&self, (left, right): (f32, f32)) -> f32 {
        self.right.min(right) - self.left.max(left)
    }
}

/// One line for each row, with a tab between columns, as spreadsheets paste it.
pub fn table(mut words: Vec<Word>) -> String {
    words.retain(|word| !word.text.trim().is_empty() && word.height > 0.0);
    if words.is_empty() {
        return String::new();
    }
    let mut heights: Vec<f32> = words.iter().map(|word| word.height).collect();
    heights.sort_by(f32::total_cmp);
    let height = heights[heights.len() / 2];

    words.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
    let mut rows: Vec<Vec<Word>> = Vec::new();
    for word in words {
        match rows.last_mut() {
            Some(row) if word.middle() - mean_middle(row) < height * 0.6 => row.push(word),
            _ => rows.push(vec![word]),
        }
    }
    let rows: Vec<Vec<Cell>> = rows.into_iter().map(|row| cells(row, height)).collect();

    // A title above the table spans every column, so it does not shape them.
    let widest = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut spans: Vec<(f32, f32)> = rows
        .iter()
        .filter(|row| widest == 1 || row.len() > 1)
        .flatten()
        .map(|cell| (cell.left, cell.right))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut columns: Vec<(f32, f32)> = Vec::new();
    for (left, right) in spans {
        match columns.last_mut() {
            Some(column) if left < column.1 => column.1 = column.1.max(right),
            _ => columns.push((left, right)),
        }
    }

    let lines: Vec<String> = rows
        .iter()
        .map(|row| {
            let mut line = vec![String::new(); columns.len()];
            for cell in row {
                // The column it covers most, or the nearest one.
                let best = (0..columns.len()).max_by(|a, b| {
                    let covers = |index: &usize| cell.overlap(columns[*index]);
                    covers(a).total_cmp(&covers(b)).then(b.cmp(a))
                });
                let place = &mut line[best.unwrap_or(0)];
                if !place.is_empty() {
                    place.push(' ');
                }
                place.push_str(&cell.text);
            }
            line.join("\t")
        })
        .collect();
    lines.join("\r\n")
}

fn mean_middle(row: &[Word]) -> f32 {
    row.iter().map(Word::middle).sum::<f32>() / row.len() as f32
}

fn cells(mut row: Vec<Word>, height: f32) -> Vec<Cell> {
    row.sort_by(|a, b| a.left.total_cmp(&b.left));
    let mut cells: Vec<Cell> = Vec::new();
    for word in row {
        match cells.last_mut() {
            // A space is about a third of a letter's height.
            Some(cell) if word.left - cell.right < height * 0.9 => {
                cell.text.push(' ');
                cell.text.push_str(word.text.trim());
                cell.right = cell.right.max(word.right());
            }
            _ => cells.push(Cell {
                text: word.text.trim().to_owned(),
                left: word.left,
                right: word.right(),
            }),
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters 10 wide and 20 high, on lines 30 apart.
    fn word(text: &str, left: f32, line: usize) -> Word {
        Word {
            text: text.into(),
            left,
            top: line as f32 * 30.0,
            width: text.chars().count() as f32 * 10.0,
            height: 20.0,
        }
    }

    #[test]
    fn columns_line_up_under_a_title_with_gaps_and_right_aligned_numbers() {
        let mut slanted = word("4.50", 260.0, 2);
        slanted.top += 5.0;
        let words = vec![
            slanted,
            word("Shopping", 0.0, 0),
            word("list", 85.0, 0),
            word("for", 130.0, 0),
            word("the", 165.0, 0),
            word("whole", 200.0, 0),
            word("week", 255.0, 0),
            word("Item", 0.0, 1),
            word("Shop", 150.0, 1),
            word("Price", 250.0, 1),
            word("Green", 0.0, 2),
            word("tea", 56.0, 2),
            word("Kioko", 150.0, 2),
            word("Rice", 0.0, 3),
            word("12.00", 250.0, 3),
        ];
        assert_eq!(
            table(words),
            "Shopping list for the whole week\t\t\r\nItem\tShop\tPrice\r\n\
             Green tea\tKioko\t4.50\r\nRice\t\t12.00"
        );
    }

    #[test]
    fn plain_lines_stay_lines() {
        let words = vec![word("two", 0.0, 1), word("one", 0.0, 0)];
        assert_eq!(table(words), "one\r\ntwo");
        assert_eq!(table(vec![word(" ", 0.0, 0)]), "");
    }
}
