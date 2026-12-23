//! Rows and columns for spreadsheets and CSV files.

use eframe::egui::{self, vec2, Align, Layout, Rect, Stroke, Ui, UiBuilder};
use std::ops::Range;

use super::find::Find;
use super::parts::{card, strong, CONTROL_RADIUS};
use super::tokens::ThemeColors;

const ROW: f32 = 34.0;

pub struct Table {
    /// Where each cell is in the text, so that Find keeps working.
    rows: Vec<Vec<Range<usize>>>,
    /// Width, and whether the column holds numbers.
    columns: Vec<(f32, bool)>,
    /// The first row names the columns.
    titles: bool,
}

impl Table {
    /// `quotes` is for CSV: a comma or a new line inside "…" belongs to the cell.
    pub fn new(text: &str, separator: u8, quotes: bool) -> Self {
        let mut rows = vec![Vec::new()];
        let (mut start, mut quoted) = (0, false);
        let mut end_cell = |rows: &mut Vec<Vec<Range<usize>>>, end: usize, next: usize| {
            let mut cell = start..end;
            let inside = &text[cell.clone()];
            if inside.ends_with('\r') {
                cell.end -= 1;
            }
            let inside = &text[cell.clone()];
            if quotes && inside.len() > 1 && inside.starts_with('"') && inside.ends_with('"') {
                cell = cell.start + 1..cell.end - 1;
            }
            rows.last_mut().unwrap().push(cell);
            start = next;
        };
        for (at, byte) in text.bytes().enumerate() {
            match byte {
                b'"' if quotes => quoted = !quoted,
                b'\n' if !quoted => {
                    end_cell(&mut rows, at, at + 1);
                    rows.push(Vec::new());
                }
                _ if byte == separator && !quoted => end_cell(&mut rows, at, at + 1),
                _ => {}
            }
        }
        end_cell(&mut rows, text.len(), text.len());
        // A last line break does not start another row.
        if text.ends_with('\n') {
            rows.pop();
        }

        let number = |cell: &Range<usize>| {
            let cell = text[cell.clone()].trim().replace([',', ' '], "");
            cell.trim_end_matches('%').parse::<f64>().is_ok()
        };
        let filled = |cell: &&Range<usize>| !text[(*cell).clone()].trim().is_empty();
        let titles = rows.len() > 1 && rows[0].iter().filter(filled).all(|cell| !number(cell));
        let count = rows.iter().map(Vec::len).max().unwrap_or(0);
        let columns = (0..count).map(|column| {
            // shortcut: long tables take their widths from the first rows only.
            let cells = || rows.iter().take(200).filter_map(|row| row.get(column));
            let longest = cells().map(|cell| text[cell.clone()].chars().count()).max();
            let width = (longest.unwrap_or(0) as f32 * 8.5 + 32.0).clamp(64.0, 360.0);
            let mut body = cells().skip(usize::from(titles)).filter(filled).peekable();
            (width, body.peek().is_some() && body.all(number))
        });
        Self {
            columns: columns.collect(),
            titles,
            rows,
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len() - usize::from(self.titles)
    }

    pub fn draw(
        &self,
        ui: &mut Ui,
        text: &str,
        find: &mut Find,
        place: (usize, usize),
        colors: ThemeColors,
    ) {
        let width: f32 = self.columns.iter().map(|column| column.0).sum();
        let target = find
            .target(place)
            .and_then(|at| self.rows.iter().position(|row| row_has(row, at)));
        card(colors, CONTROL_RADIUS).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::both()
                .id_salt(place)
                .auto_shrink([true, true])
                .show_rows(ui, ROW, self.rows.len(), |ui, shown| {
                    if let Some(row) = target.filter(|row| !shown.contains(row)) {
                        let y = ui.min_rect().top() + (row as f32 - shown.start as f32) * ROW;
                        let rect = Rect::from_min_size(
                            egui::pos2(ui.min_rect().left(), y),
                            vec2(1.0, ROW),
                        );
                        ui.scroll_to_rect(rect, Some(Align::Center));
                        ui.ctx().request_repaint();
                    }
                    for index in shown {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(width, ROW), egui::Sense::hover());
                        let line = Stroke::new(1.0, colors.border);
                        if index + 1 < self.rows.len() {
                            ui.painter().hline(rect.x_range(), rect.bottom(), line);
                        }
                        self.draw_row(ui, rect, text, index, find, place, colors);
                    }
                });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row(
        &self,
        ui: &mut Ui,
        rect: Rect,
        text: &str,
        index: usize,
        find: &mut Find,
        place: (usize, usize),
        colors: ThemeColors,
    ) {
        let title = self.titles && index == 0;
        let font = if title {
            strong(ui, 14.0)
        } else {
            egui::FontId::proportional(14.0)
        };
        let mut left = rect.left();
        for (cell, (width, number)) in self.rows[index].iter().zip(&self.columns) {
            let area = Rect::from_min_size(egui::pos2(left, rect.top()), vec2(*width, ROW));
            left += width;
            let jump = find.target(place).is_some_and(|at| cell.contains(&at));
            if cell.is_empty() || !(jump || ui.clip_rect().intersects(area)) {
                continue;
            }
            let mut job = egui::text::LayoutJob::simple_singleline(
                text[cell.clone()].to_string(),
                font.clone(),
                colors.text,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(width - 24.0);
            let layout = if *number {
                Layout::right_to_left(Align::Center)
            } else {
                Layout::left_to_right(Align::Center)
            };
            let inner = area.shrink2(vec2(12.0, 0.0));
            ui.scope_builder(UiBuilder::new().max_rect(inner).layout(layout), |ui| {
                find.show_part(ui, job, place, cell.start, colors);
            });
        }
    }
}

fn row_has(row: &[Range<usize>], at: usize) -> bool {
    row.first().is_some_and(|cell| cell.start <= at) && row.last().is_some_and(|it| at <= it.end)
}

#[cfg(test)]
mod tests {
    use super::Table;

    fn cells<'a>(text: &'a str, table: &Table) -> Vec<Vec<&'a str>> {
        let row = |row: &Vec<std::ops::Range<usize>>| {
            row.iter().map(|cell| &text[cell.clone()]).collect()
        };
        table.rows.iter().map(row).collect()
    }

    #[test]
    fn csv_quotes_keep_commas_and_lines_together() {
        let text = "Name,Cost\r\n\"Tea, green\",12\r\n\"two\nlines\",3\r\n";
        let table = Table::new(text, b',', true);
        assert_eq!(
            cells(text, &table),
            [["Name", "Cost"], ["Tea, green", "12"], ["two\nlines", "3"]]
        );
        assert!(table.titles && table.len() == 2);
        assert_eq!(
            table.columns.iter().map(|it| it.1).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn odd_text_does_not_break_a_table() {
        for text in ["", "\n", "\"", "a,\"b", "é,\r\n,,,\n"] {
            let table = Table::new(text, b',', true);
            assert_eq!(cells(text, &table).len(), table.rows.len());
        }
    }
}
