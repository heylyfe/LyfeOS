use crate::calculator::{
    convert_text, evaluate, evaluate_text, format_decimal, CalculatorError, Category, Mode,
};
use rust_decimal::Decimal;

const MAX_EXPRESSION_CHARS: usize = 256;
const MAX_HISTORY: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub expression: String,
    pub result: String,
}

#[derive(Clone, Debug)]
pub struct CalculatorSession {
    expression: String,
    mode: Mode,
    memory: Decimal,
    history: Vec<HistoryEntry>,
}

impl Default for CalculatorSession {
    fn default() -> Self {
        Self {
            expression: String::new(),
            mode: Mode::Standard,
            memory: Decimal::ZERO,
            history: Vec::new(),
        }
    }
}

impl CalculatorSession {
    pub fn expression(&self) -> &str {
        &self.expression
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn memory(&self) -> Decimal {
        self.memory
    }

    pub fn history(&self) -> &[HistoryEntry] {
        &self.history
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            Mode::Standard => Mode::Scientific,
            Mode::Scientific => Mode::Standard,
        };
    }

    pub fn clear(&mut self) {
        self.expression.clear();
    }

    pub fn backspace(&mut self) {
        self.expression.pop();
    }

    pub fn push(&mut self, text: &str) -> Result<(), CalculatorError> {
        if text.is_empty()
            || !text.is_ascii()
            || text.chars().any(char::is_control)
            || self.expression.chars().count() + text.chars().count() > MAX_EXPRESSION_CHARS
        {
            return Err(CalculatorError(
                "expression must be ASCII and at most 256 characters".into(),
            ));
        }
        self.expression.push_str(text);
        Ok(())
    }

    pub fn toggle_sign(&mut self) {
        if self.expression.starts_with("-(") && self.expression.ends_with(')') {
            self.expression.truncate(self.expression.len() - 1);
            self.expression.remove(0);
            self.expression.remove(0);
        } else if self.expression.starts_with('-') {
            self.expression.remove(0);
        } else if !self.expression.is_empty() {
            self.expression = format!("-({})", self.expression);
        }
    }

    pub fn evaluate(&mut self) -> Result<String, CalculatorError> {
        let expression = self.expression.trim().to_owned();
        let result = evaluate_expression(&expression, self.mode)?;
        self.history.push(HistoryEntry {
            expression,
            result: result.clone(),
        });
        if self.history.len() > MAX_HISTORY {
            self.history.remove(0);
        }
        self.expression = result.clone();
        Ok(result)
    }

    pub fn memory_add(&mut self, subtract: bool) -> Result<Decimal, CalculatorError> {
        let value = evaluate(&self.expression, self.mode)?;
        self.memory = if subtract {
            self.memory
                .checked_sub(value)
                .ok_or_else(|| CalculatorError("memory overflow".into()))?
        } else {
            self.memory
                .checked_add(value)
                .ok_or_else(|| CalculatorError("memory overflow".into()))?
        };
        Ok(self.memory)
    }

    pub fn memory_recall(&mut self) {
        self.expression = format_decimal(self.memory);
    }

    pub fn recall(&mut self, index: usize) -> Result<(), CalculatorError> {
        let entry = self
            .history
            .get(index)
            .ok_or_else(|| CalculatorError("unknown history entry".into()))?;
        self.expression = entry.expression.clone();
        Ok(())
    }
}

fn evaluate_expression(expression: &str, mode: Mode) -> Result<String, CalculatorError> {
    if expression == "convert" || expression.starts_with("convert ") {
        let arguments = expression
            .strip_prefix("convert")
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>();
        if arguments.len() != 4 {
            return Err(CalculatorError(
                "usage: convert <category> <value> <from> <to>".into(),
            ));
        }
        let category = Category::parse(arguments[0])
            .ok_or_else(|| CalculatorError(format!("unknown category {}", arguments[0])))?;
        return convert_text(category, arguments[1], arguments[2], arguments[3]);
    }
    evaluate_text(expression, mode)
}
