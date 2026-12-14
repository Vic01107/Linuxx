use crate::core::{Document, DocumentType};
use parking_lot::RwLock;
use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Cell coordinate (column, row) - 0-indexed
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellPos {
    pub col: u32,
    pub row: u32,
}

impl CellPos {
    pub fn new(col: u32, row: u32) -> Self {
        Self { col, row }
    }

    pub fn from_a1(s: &str) -> Option<Self> {
        let mut col = 0u32;
        let mut row = 0u32;
        let mut parsing_col = true;

        for ch in s.chars() {
            if parsing_col && ch.is_ascii_alphabetic() {
                col = col * 26 + (ch.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
            } else if ch.is_ascii_digit() {
                parsing_col = false;
                row = row * 10 + (ch as u32 - '0' as u32);
            } else {
                return None;
            }
        }

        if col > 0 && row > 0 {
            Some(Self::new(col - 1, row - 1))
        } else {
            None
        }
    }

    pub fn to_a1(&self) -> String {
        let mut col = self.col + 1;
        let mut result = String::new();
        while col > 0 {
            col -= 1;
            result.push((b'A' + (col % 26) as u8) as char);
            col /= 26;
        }
        result.chars().rev().collect::<String>() + &(self.row + 1).to_string()
    }
}

/// Cell value types
#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    Empty,
    Number(f64),
    Text(String),
    Boolean(bool),
    Formula(String), // Starts with '='
    Error(CellError),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CellError {
    DivZero,
    Value,
    Ref,
    Name,
    Num,
    NA,
}

impl CellValue {
    pub fn as_number(&self) -> Option<f64> {
        match self {
            CellValue::Number(n) => Some(*n),
            CellValue::Boolean(b) => Some(if *b { 1.0 } else { 0.0 }),
            CellValue::Text(s) => s.parse().ok(),
            _ => None,
        }
    }

    pub fn as_text(&self) -> String {
        match self {
            CellValue::Empty => String::new(),
            CellValue::Number(n) => {
                if n.fract() == 0.0 && *n < 1e15 {
                    format!("{:.0}", n)
                } else {
                    n.to_string()
                }
            }
            CellValue::Text(s) => s.clone(),
            CellValue::Boolean(b) => b.to_string(),
            CellValue::Formula(f) => f.clone(),
            CellValue::Error(e) => format!("#{}", match e {
                CellError::DivZero => "DIV/0!",
                CellError::Value => "VALUE!",
                CellError::Ref => "REF!",
                CellError::Name => "NAME?",
                CellError::Num => "NUM!",
                CellError::NA => "N/A",
            }),
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, CellValue::Empty)
    }

    pub fn is_formula(&self) -> bool {
        matches!(self, CellValue::Formula(_))
    }
}

/// Cell style
#[derive(Debug, Clone, Default)]
pub struct CellStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub font_size: u32,
    pub font_family: String,
    pub text_color: Option<String>,
    pub bg_color: Option<String>,
    pub alignment: Alignment,
    pub format: String, // number format
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
}

/// Single cell
#[derive(Debug, Clone)]
pub struct Cell {
    pub value: CellValue,
    pub style: CellStyle,
    pub computed_value: Option<CellValue>, // For formulas
    pub dependencies: Vec<CellPos>,         // Cells this formula depends on
    pub dependents: Vec<CellPos>,           // Cells that depend on this
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            value: CellValue::Empty,
            style: CellStyle::default(),
            computed_value: None,
            dependencies: Vec::new(),
            dependents: Vec::new(),
        }
    }
}

/// Sheet/worksheet
#[derive(Debug)]
pub struct Sheet {
    name: String,
    cells: RwLock<HashMap<CellPos, Cell>>,
    row_heights: RwLock<HashMap<u32, f64>>,
    col_widths: RwLock<HashMap<u32, f64>>,
    max_col: RwLock<u32>,
    max_row: RwLock<u32>,
    // Formula engine
    formula_engine: Arc<FormulaEngine>,
}

impl Sheet {
    pub fn new(name: String, formula_engine: Arc<FormulaEngine>) -> Self {
        Self {
            name,
            cells: RwLock::new(HashMap::new()),
            row_heights: RwLock::new(HashMap::new()),
            col_widths: RwLock::new(HashMap::new()),
            max_col: RwLock::new(0),
            max_row: RwLock::new(0),
            formula_engine,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn get_cell(&self, pos: CellPos) -> Cell {
        self.cells.read().get(&pos).cloned().unwrap_or_default()
    }

    pub fn set_cell(&self, pos: CellPos, mut cell: Cell) {
        let mut cells = self.cells.write();
        cells.insert(pos, cell);
        *self.max_col.write() = self.max_col.read().max(pos.col);
        *self.max_row.write() = self.max_row.read().max(pos.row);
    }

    pub fn set_value(&self, pos: CellPos, value: CellValue) {
        let mut cell = self.get_cell(pos);

        // If it was a formula, remove from dependency graph
        if cell.value.is_formula() {
            self.formula_engine.remove_formula(pos);
        }

        cell.value = value;
        cell.computed_value = None;
        cell.dependencies.clear();
        self.set_cell(pos, cell);
    }

    pub fn set_formula(&self, pos: CellPos, formula: String, dependencies: Vec<CellPos>) {
        let mut cell = self.get_cell(pos);
        cell.value = CellValue::Formula(formula);
        cell.dependencies = dependencies.clone();
        cell.computed_value = None;
        self.set_cell(pos, cell);

        // Register in formula engine
        self.formula_engine.add_formula(pos, dependencies);
    }

    pub fn get_computed_value(&self, pos: CellPos) -> CellValue {
        let cell = self.get_cell(pos);
        if let Some(computed) = cell.computed_value {
            computed
        } else {
            cell.value
        }
    }

    pub fn set_computed_value(&self, pos: CellPos, value: CellValue) {
        let mut cells = self.cells.write();
        if let Some(cell) = cells.get_mut(&pos) {
            cell.computed_value = Some(value);
        }
    }

    pub fn get_range(&self, start: CellPos, end: CellPos) -> Vec<Vec<Cell>> {
        let cells = self.cells.read();
        let mut result = Vec::new();
        for row in start.row..=end.row {
            let mut row_vec = Vec::new();
            for col in start.col..=end.col {
                row_vec.push(cells.get(&CellPos::new(col, row)).cloned().unwrap_or_default());
            }
            result.push(row_vec);
        }
        result
    }

    pub fn used_range(&self) -> (CellPos, CellPos) {
        let cells = self.cells.read();
        if cells.is_empty() {
            return (CellPos::new(0, 0), CellPos::new(0, 0));
        }
        let min_col = *cells.keys().map(|p| p.col).min().unwrap_or(&0);
        let min_row = *cells.keys().map(|p| p.row).min().unwrap_or(&0);
        let max_col = *self.max_col.read();
        let max_row = *self.max_row.read();
        (CellPos::new(min_col, min_row), CellPos::new(max_col, max_row))
    }
}

/// Formula Engine - handles parsing, dependency tracking, and evaluation
pub struct FormulaEngine {
    // Map from cell position to its formula AST
    formulas: RwLock<HashMap<CellPos, FormulaAST>>,
    // Dependency graph: cell -> cells that depend on it
    dependents: RwLock<HashMap<CellPos, Vec<CellPos>>>,
    // Reverse: cell -> cells it depends on
    dependencies: RwLock<HashMap<CellPos, Vec<CellPos>>>,
    // Evaluation cache
    eval_cache: RwLock<HashMap<CellPos, CellValue>>,
}

impl FormulaEngine {
    pub fn new() -> Self {
        Self {
            formulas: RwLock::new(HashMap::new()),
            dependents: RwLock::new(HashMap::new()),
            dependencies: RwLock::new(HashMap::new()),
            eval_cache: RwLock::new(HashMap::new()),
        }
    }

    pub fn add_formula(&self, pos: CellPos, deps: Vec<CellPos>) {
        let mut deps_map = self.dependencies.write();
        deps_map.insert(pos, deps.clone());

        let mut dependents_map = self.dependents.write();
        for dep in deps {
            dependents_map.entry(dep).or_default().push(pos);
        }
    }

    pub fn remove_formula(&self, pos: CellPos) {
        if let Some(deps) = self.dependencies.write().remove(&pos) {
            let mut dependents_map = self.dependents.write();
            for dep in deps {
                if let Some(list) = dependents_map.get_mut(&dep) {
                    list.retain(|&p| p != pos);
                }
            }
        }
        self.formulas.write().remove(&pos);
        self.eval_cache.write().remove(&pos);
    }

    pub fn set_formula_ast(&self, pos: CellPos, ast: FormulaAST) {
        self.formulas.write().insert(pos, ast);
        self.eval_cache.write().remove(&pos);
    }

    pub fn get_formula_ast(&self, pos: CellPos) -> Option<FormulaAST> {
        self.formulas.read().get(&pos).cloned()
    }

    /// Get all cells that need recalculation when `pos` changes (topological order)
    pub fn get_dependents_sorted(&self, pos: CellPos) -> Vec<CellPos> {
        let dependents_map = self.dependents.read();
        let mut visited = std::collections::HashSet::new();
        let mut result = Vec::new();

        fn visit(dependents_map: &HashMap<CellPos, Vec<CellPos>>, pos: CellPos, visited: &mut std::collections::HashSet<CellPos>, result: &mut Vec<CellPos>) {
            if visited.contains(&pos) { return; }
            visited.insert(pos);

            if let Some(deps) = dependents_map.get(&pos) {
                for &dep in deps {
                    visit(dependents_map, dep, visited, result);
                }
            }
            result.push(pos);
        }

        visit(&dependents_map, pos, &mut visited, &mut result);
        result
    }

    /// Evaluate a formula AST with current sheet values
    pub fn evaluate(&self, sheet: &Sheet, ast: &FormulaAST) -> CellValue {
        match ast {
            FormulaAST::Number(n) => CellValue::Number(*n),
            FormulaAST::String(s) => CellValue::Text(s.clone()),
            FormulaAST::Boolean(b) => CellValue::Boolean(*b),
            FormulaAST::CellRef(pos) => sheet.get_computed_value(*pos),
            FormulaAST::RangeRef(start, end) => {
                // Return range as array for functions like SUM
                CellValue::Text(format!("RANGE:{}:{}", start.to_a1(), end.to_a1()))
            }
            FormulaAST::Function { name, args } => {
                self.eval_function(name, args, sheet)
            }
            FormulaAST::BinaryOp { left, op, right } => {
                self.eval_binary_op(left, op, right, sheet)
            }
            FormulaAST::UnaryOp { op, expr } => {
                self.eval_unary_op(op, expr, sheet)
            }
        }
    }

    fn eval_function(&self, name: &str, args: &[FormulaAST], sheet: &Sheet) -> CellValue {
        let func = name.to_uppercase();
        let evaluated_args: Vec<CellValue> = args.iter().map(|a| self.evaluate(sheet, a)).collect();

        match func.as_str() {
            "SUM" => {
                let mut sum = 0.0;
                for arg in evaluated_args {
                    sum += arg.as_number().unwrap_or(0.0);
                }
                CellValue::Number(sum)
            }
            "AVERAGE" => {
                let nums: Vec<f64> = evaluated_args.iter().filter_map(|v| v.as_number()).collect();
                if nums.is_empty() { return CellValue::Error(CellError::DivZero); }
                CellValue::Number(nums.iter().sum::<f64>() / nums.len() as f64)
            }
            "COUNT" => {
                let count = evaluated_args.iter().filter(|v| !v.is_empty()).count();
                CellValue::Number(count as f64)
            }
            "COUNTA" => {
                let count = evaluated_args.iter().filter(|v| !v.is_empty()).count();
                CellValue::Number(count as f64)
            }
            "MAX" => {
                let nums: Vec<f64> = evaluated_args.iter().filter_map(|v| v.as_number()).collect();
                if nums.is_empty() { return CellValue::Error(CellError::Num); }
                CellValue::Number(nums.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b)))
            }
            "MIN" => {
                let nums: Vec<f64> = evaluated_args.iter().filter_map(|v| v.as_number()).collect();
                if nums.is_empty() { return CellValue::Error(CellError::Num); }
                CellValue::Number(nums.iter().fold(f64::INFINITY, |a, &b| a.min(b)))
            }
            "IF" => {
                if evaluated_args.len() < 3 { return CellValue::Error(CellError::Value); }
                let cond = evaluated_args[0].as_number().unwrap_or(0.0) != 0.0;
                if cond { evaluated_args[1].clone() } else { evaluated_args[2].clone() }
            }
            "ABS" => {
                if evaluated_args.is_empty() { return CellValue::Error(CellError::Value); }
                CellValue::Number(evaluated_args[0].as_number().unwrap_or(0.0).abs())
            }
            "ROUND" => {
                if evaluated_args.is_empty() { return CellValue::Error(CellError::Value); }
                let digits = evaluated_args.get(1).and_then(|v| v.as_number()).unwrap_or(0.0) as i32;
                let val = evaluated_args[0].as_number().unwrap_or(0.0);
                let factor = 10.0_f64.powi(digits);
                CellValue::Number((val * factor).round() / factor)
            }
            "CONCAT" | "CONCATENATE" => {
                let text: String = evaluated_args.iter().map(|v| v.as_text()).collect();
                CellValue::Text(text)
            }
            "LEFT" => {
                if evaluated_args.len() < 2 { return CellValue::Error(CellError::Value); }
                let text = evaluated_args[0].as_text();
                let n = evaluated_args[1].as_number().unwrap_or(0.0) as usize;
                CellValue::Text(text.chars().take(n).collect())
            }
            "RIGHT" => {
                if evaluated_args.len() < 2 { return CellValue::Error(CellError::Value); }
                let text = evaluated_args[0].as_text();
                let n = evaluated_args[1].as_number().unwrap_or(0.0) as usize;
                CellValue::Text(text.chars().rev().take(n).collect::<String>().chars().rev().collect())
            }
            "MID" => {
                if evaluated_args.len() < 3 { return CellValue::Error(CellError::Value); }
                let text = evaluated_args[0].as_text();
                let start = evaluated_args[1].as_number().unwrap_or(1.0) as usize;
                let len = evaluated_args[2].as_number().unwrap_or(0.0) as usize;
                if start == 0 { return CellValue::Text(String::new()); }
                CellValue::Text(text.chars().skip(start - 1).take(len).collect())
            }
            "LEN" => {
                if evaluated_args.is_empty() { return CellValue::Error(CellError::Value); }
                CellValue::Number(evaluated_args[0].as_text().len() as f64)
            }
            "TRIM" => {
                if evaluated_args.is_empty() { return CellValue::Error(CellError::Value); }
                CellValue::Text(evaluated_args[0].as_text().trim().to_string())
            }
            "UPPER" => {
                if evaluated_args.is_empty() { return CellValue::Error(CellError::Value); }
                CellValue::Text(evaluated_args[0].as_text().to_uppercase())
            }
            "LOWER" => {
                if evaluated_args.is_empty() { return CellValue::Error(CellError::Value); }
                CellValue::Text(evaluated_args[0].as_text().to_lowercase())
            }
            "NOW" | "TODAY" => {
                use chrono::Local;
                let now = Local::now();
                CellValue::Number(now.timestamp() as f64 / 86400.0 + 25569.0) // Excel date serial
            }
            _ => CellValue::Error(CellError::Name),
        }
    }

    fn eval_binary_op(&self, left: &FormulaAST, op: &BinaryOperator, right: &FormulaAST, sheet: &Sheet) -> CellValue {
        let l = self.evaluate(sheet, left);
        let r = self.evaluate(sheet, right);

        let ln = l.as_number();
        let rn = r.as_number();

        match op {
            BinaryOperator::Add => {
                if let (Some(l), Some(r)) = (ln, rn) {
                    CellValue::Number(l + r)
                } else {
                    CellValue::Error(CellError::Value)
                }
            }
            BinaryOperator::Subtract => {
                if let (Some(l), Some(r)) = (ln, rn) {
                    CellValue::Number(l - r)
                } else {
                    CellValue::Error(CellError::Value)
                }
            }
            BinaryOperator::Multiply => {
                if let (Some(l), Some(r)) = (ln, rn) {
                    CellValue::Number(l * r)
                } else {
                    CellValue::Error(CellError::Value)
                }
            }
            BinaryOperator::Divide => {
                if let (Some(l), Some(r)) = (ln, rn) {
                    if r == 0.0 { CellValue::Error(CellError::DivZero) } else { CellValue::Number(l / r) }
                } else {
                    CellValue::Error(CellError::Value)
                }
            }
            BinaryOperator::Power => {
                if let (Some(l), Some(r)) = (ln, rn) {
                    CellValue::Number(l.powf(r))
                } else {
                    CellValue::Error(CellError::Value)
                }
            }
            BinaryOperator::Concat => {
                CellValue::Text(l.as_text() + &r.as_text())
            }
            BinaryOperator::Equal => CellValue::Boolean(l.as_text() == r.as_text()),
            BinaryOperator::NotEqual => CellValue::Boolean(l.as_text() != r.as_text()),
            BinaryOperator::LessThan => {
                if let (Some(l), Some(r)) = (ln, rn) { CellValue::Boolean(l < r) } else { CellValue::Error(CellError::Value) }
            }
            BinaryOperator::LessEqual => {
                if let (Some(l), Some(r)) = (ln, rn) { CellValue::Boolean(l <= r) } else { CellValue::Error(CellError::Value) }
            }
            BinaryOperator::GreaterThan => {
                if let (Some(l), Some(r)) = (ln, rn) { CellValue::Boolean(l > r) } else { CellValue::Error(CellError::Value) }
            }
            BinaryOperator::GreaterEqual => {
                if let (Some(l), Some(r)) = (ln, rn) { CellValue::Boolean(l >= r) } else { CellValue::Error(CellError::Value) }
            }
        }
    }

    fn eval_unary_op(&self, op: &UnaryOperator, expr: &FormulaAST, sheet: &Sheet) -> CellValue {
        let val = self.evaluate(sheet, expr);
        match op {
            UnaryOperator::Minus => {
                if let Some(n) = val.as_number() { CellValue::Number(-n) } else { CellValue::Error(CellError::Value) }
            }
            UnaryOperator::Plus => val,
            UnaryOperator::Percent => {
                if let Some(n) = val.as_number() { CellValue::Number(n / 100.0) } else { CellValue::Error(CellError::Value) }
            }
        }
    }

    /// Recalculate all formulas affected by a cell change
    pub fn recalculate_from(&self, sheet: &Sheet, changed_pos: CellPos) {
        let dependents = self.get_dependents_sorted(changed_pos);
        for pos in dependents {
            if let Some(ast) = self.get_formula_ast(pos) {
                let result = self.evaluate(sheet, &ast);
                sheet.set_computed_value(pos, result);
            }
        }
    }
}

impl Default for FormulaEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Formula AST (Abstract Syntax Tree)
#[derive(Debug, Clone, PartialEq)]
pub enum FormulaAST {
    Number(f64),
    String(String),
    Boolean(bool),
    CellRef(CellPos),
    RangeRef(CellPos, CellPos),
    Function { name: String, args: Vec<FormulaAST> },
    BinaryOp { left: Box<FormulaAST>, op: BinaryOperator, right: Box<FormulaAST> },
    UnaryOp { op: UnaryOperator, expr: Box<FormulaAST> },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinaryOperator {
    Add, Subtract, Multiply, Divide, Power, Concat,
    Equal, NotEqual, LessThan, LessEqual, GreaterThan, GreaterEqual,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnaryOperator {
    Minus, Plus, Percent,
}

/// Formula Parser - recursive descent parser for spreadsheet formulas
pub struct FormulaParser {
    input: String,
    pos: usize,
    current_char: Option<char>,
}

impl FormulaParser {
    pub fn parse(formula: &str) -> Result<FormulaAST, ParseError> {
        let mut parser = FormulaParser {
            input: formula.to_string(),
            pos: 0,
            current_char: None,
        };
        parser.advance();
        let ast = parser.parse_expression()?;
        parser.skip_whitespace();
        if parser.current_char.is_some() {
            return Err(ParseError::UnexpectedChar(parser.current_char.unwrap()));
        }
        Ok(ast)
    }

    fn advance(&mut self) {
        self.current_char = self.input.chars().nth(self.pos);
        self.pos += 1;
    }

    fn skip_whitespace(&mut self) {
        while self.current_char.map(|c| c.is_whitespace()).unwrap_or(false) {
            self.advance();
        }
    }

    fn parse_expression(&mut self) -> Result<FormulaAST, ParseError> {
        self.parse_concat()
    }

    fn parse_concat(&mut self) -> Result<FormulaAST, ParseError> {
        let mut left = self.parse_comparison()?;
        while self.current_char == Some('&') {
            self.advance();
            let right = self.parse_comparison()?;
            left = FormulaAST::BinaryOp {
                left: Box::new(left),
                op: BinaryOperator::Concat,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<FormulaAST, ParseError> {
        let mut left = self.parse_add_sub()?;
        loop {
            self.skip_whitespace();
            let op = match self.current_char {
                Some('=') => { self.advance(); BinaryOperator::Equal }
                Some('<') => {
                    self.advance();
                    if self.current_char == Some('=') { self.advance(); BinaryOperator::LessEqual }
                    else if self.current_char == Some('>') { self.advance(); BinaryOperator::NotEqual }
                    else { BinaryOperator::LessThan }
                }
                Some('>') => {
                    self.advance();
                    if self.current_char == Some('=') { self.advance(); BinaryOperator::GreaterEqual }
                    else { BinaryOperator::GreaterThan }
                }
                _ => break,
            };
            self.skip_whitespace();
            let right = self.parse_add_sub()?;
            left = FormulaAST::BinaryOp {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_add_sub(&mut self) -> Result<FormulaAST, ParseError> {
        let mut left = self.parse_mul_div()?;
        loop {
            self.skip_whitespace();
            let op = match self.current_char {
                Some('+') => { self.advance(); BinaryOperator::Add }
                Some('-') => { self.advance(); BinaryOperator::Subtract }
                _ => break,
            };
            let right = self.parse_mul_div()?;
            left = FormulaAST::BinaryOp {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_mul_div(&mut self) -> Result<FormulaAST, ParseError> {
        let mut left = self.parse_power()?;
        loop {
            self.skip_whitespace();
            let op = match self.current_char {
                Some('*') => { self.advance(); BinaryOperator::Multiply }
                Some('/') => { self.advance(); BinaryOperator::Divide }
                _ => break,
            };
            let right = self.parse_power()?;
            left = FormulaAST::BinaryOp {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_power(&mut self) -> Result<FormulaAST, ParseError> {
        let mut left = self.parse_unary()?;
        self.skip_whitespace();
        if self.current_char == Some('^') {
            self.advance();
            let right = self.parse_unary()?;
            left = FormulaAST::BinaryOp {
                left: Box::new(left),
                op: BinaryOperator::Power,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<FormulaAST, ParseError> {
        self.skip_whitespace();
        match self.current_char {
            Some('+') => { self.advance(); Ok(self.parse_unary()?) }
            Some('-') => {
                self.advance();
                let expr = self.parse_unary()?;
                Ok(FormulaAST::UnaryOp { op: UnaryOperator::Minus, expr: Box::new(expr) })
            }
            Some('%') => {
                self.advance();
                let expr = self.parse_unary()?;
                Ok(FormulaAST::UnaryOp { op: UnaryOperator::Percent, expr: Box::new(expr) })
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<FormulaAST, ParseError> {
        self.skip_whitespace();

        match self.current_char {
            Some('('') => {
                self.advance();
                let expr = self.parse_expression()?;
                self.skip_whitespace();
                if self.current_char == Some(')') {
                    self.advance();
                    Ok(expr)
                } else {
                    Err(ParseError::ExpectedParen)
                }
            }
            Some('"') => self.parse_string(),
            Some(c) if c.is_ascii_digit() || c == '.' => self.parse_number(),
            Some(c) if c.is_ascii_alphabetic() => self.parse_identifier(),
            Some(c) => Err(ParseError::UnexpectedChar(c)),
            None => Err(ParseError::UnexpectedEnd),
        }
    }

    fn parse_number(&mut self) -> Result<FormulaAST, ParseError> {
        let mut s = String::new();
        let mut has_dot = false;
        while let Some(c) = self.current_char {
            if c.is_ascii_digit() {
                s.push(c);
                self.advance();
            } else if c == '.' && !has_dot {
                s.push(c);
                has_dot = true;
                self.advance();
            } else {
                break;
            }
        }
        s.parse::<f64>()
            .map(FormulaAST::Number)
            .map_err(|_| ParseError::InvalidNumber)
    }

    fn parse_string(&mut self) -> Result<FormulaAST, ParseError> {
        self.advance(); // skip opening quote
        let mut s = String::new();
        while let Some(c) = self.current_char {
            if c == '"' {
                self.advance();
                // Check for escaped quote
                if self.current_char == Some('"') {
                    s.push('"');
                    self.advance();
                } else {
                    break;
                }
            } else {
                s.push(c);
                self.advance();
            }
        }
        Ok(FormulaAST::String(s))
    }

    fn parse_identifier(&mut self) -> Result<FormulaAST, ParseError> {
        let mut s = String::new();
        while let Some(c) = self.current_char {
            if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
                s.push(c);
                self.advance();
            } else {
                break;
            }
        }
        self.skip_whitespace();

        // Check if it's a function call
        if self.current_char == Some('('') {
            self.advance(); // skip '('
            let mut args = Vec::new();
            self.skip_whitespace();
            if self.current_char != Some(')') {
                loop {
                    args.push(self.parse_expression()?);
                    self.skip_whitespace();
                    if self.current_char == Some(',') {
                        self.advance();
                        self.skip_whitespace();
                    } else {
                        break;
                    }
                }
            }
            if self.current_char == Some(')') {
                self.advance();
                Ok(FormulaAST::Function { name: s.to_uppercase(), args })
            } else {
                Err(ParseError::ExpectedParen)
            }
        } else if s.contains(':') {
            // Range reference A1:B2
            let parts: Vec<&str> = s.split(':').collect();
            if parts.len() == 2 {
                let start = CellPos::from_a1(parts[0]).ok_or(ParseError::InvalidCellRef)?;
                let end = CellPos::from_a1(parts[1]).ok_or(ParseError::InvalidCellRef)?;
                Ok(FormulaAST::RangeRef(start, end))
            } else {
                Err(ParseError::InvalidCellRef)
            }
        } else {
            // Cell reference
            CellPos::from_a1(&s)
                .map(FormulaAST::CellRef)
                .ok_or(ParseError::InvalidCellRef)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    UnexpectedChar(char),
    UnexpectedEnd,
    ExpectedParen,
    InvalidNumber,
    InvalidCellRef,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::UnexpectedChar(c) => write!(f, "Unexpected character: {}", c),
            ParseError::UnexpectedEnd => write!(f, "Unexpected end of input"),
            ParseError::ExpectedParen => write!(f, "Expected closing parenthesis"),
            ParseError::InvalidNumber => write!(f, "Invalid number format"),
            ParseError::InvalidCellRef => write!(f, "Invalid cell reference"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Calc document model with formula engine
#[derive(Debug)]
pub struct CalcModel {
    sheets: RwLock<Vec<Arc<Sheet>>>,
    active_sheet: RwLock<usize>,
    path: RwLock<Option<PathBuf>>,
    title: RwLock<String>,
    modified: RwLock<bool>,
    formula_engine: Arc<FormulaEngine>,
}

impl CalcModel {
    pub fn new() -> Self {
        let formula_engine = Arc::new(FormulaEngine::new());
        let sheet = Arc::new(Sheet::new("Sheet1".to_string(), formula_engine.clone()));
        Self {
            sheets: RwLock::new(vec![sheet]),
            active_sheet: RwLock::new(0),
            path: RwLock::new(None),
            title: RwLock::new("Untitled".to_string()),
            modified: RwLock::new(false),
            formula_engine,
        }
    }

    pub fn from_file(path: &PathBuf) -> Result<Self, anyhow::Error> {
        // TODO: Implement ODS/XLSX/CSV parsing
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string();

        let mut model = Self::new();
        *model.path.write() = Some(path.clone());
        *model.title.write() = title;
        Ok(model)
    }

    pub fn sheets(&self) -> Vec<Arc<Sheet>> {
        self.sheets.read().clone()
    }

    pub fn sheet_count(&self) -> usize {
        self.sheets.read().len()
    }

    pub fn active_sheet(&self) -> Arc<Sheet> {
        let idx = *self.active_sheet.read();
        self.sheets.read()[idx].clone()
    }

    pub fn set_active_sheet(&self, index: usize) {
        if index < self.sheets.read().len() {
            *self.active_sheet.write() = index;
        }
    }

    pub fn add_sheet(&self, name: String) -> usize {
        let sheet = Arc::new(Sheet::new(name, self.formula_engine.clone()));
        let mut sheets = self.sheets.write();
        sheets.push(sheet);
        sheets.len() - 1
    }

    pub fn remove_sheet(&self, index: usize) -> bool {
        let mut sheets = self.sheets.write();
        if sheets.len() > 1 && index < sheets.len() {
            sheets.remove(index);
            if *self.active_sheet.read() >= sheets.len() {
                *self.active_sheet.write() = sheets.len() - 1;
            }
            true
        } else {
            false
        }
    }

    pub fn formula_engine(&self) -> &Arc<FormulaEngine> {
        &self.formula_engine
    }

    /// Set cell value and trigger recalculation
    pub fn set_cell_value(&self, pos: CellPos, value: CellValue) {
        let sheet = self.active_sheet();

        if let CellValue::Formula(formula_str) = &value {
            // Parse formula
            match FormulaParser::parse(formula_str.trim_start_matches('=')) {
                Ok(ast) => {
                    // Extract dependencies
                    let deps = Self::extract_dependencies(&ast);
                    sheet.set_formula(pos, formula_str.clone(), deps.clone());
                    self.formula_engine.set_formula_ast(pos, ast);

                    // Evaluate and set computed value
                    let result = self.formula_engine.evaluate(&sheet, &sheet.get_cell(pos).value);
                    sheet.set_computed_value(pos, result);

                    // Recalculate dependents
                    self.formula_engine.recalculate_from(&sheet, pos);
                }
                Err(e) => {
                    // Invalid formula - store as text
                    sheet.set_value(pos, CellValue::Text(formula_str.clone()));
                }
            }
        } else {
            sheet.set_value(pos, value);
            // Recalculate dependents
            self.formula_engine.recalculate_from(&sheet, pos);
        }

        *self.modified.write() = true;
    }

    /// Extract cell dependencies from a formula AST (public for testing)
    pub fn extract_dependencies(ast: &FormulaAST) -> Vec<CellPos> {
        let mut deps = Vec::new();
        Self::collect_deps(ast, &mut deps);
        deps
    }

    fn collect_deps(ast: &FormulaAST, deps: &mut Vec<CellPos>) {
        match ast {
            FormulaAST::CellRef(pos) => deps.push(*pos),
            FormulaAST::RangeRef(start, end) => {
                for row in start.row..=end.row {
                    for col in start.col..=end.col {
                        deps.push(CellPos::new(col, row));
                    }
                }
            }
            FormulaAST::Function { args, .. } => {
                for arg in args {
                    Self::collect_deps(arg, deps);
                }
            }
            FormulaAST::BinaryOp { left, right, .. } => {
                Self::collect_deps(left, deps);
                Self::collect_deps(right, deps);
            }
            FormulaAST::UnaryOp { expr, .. } => {
                Self::collect_deps(expr, deps);
            }
            _ => {}
        }
    }
}

impl Default for CalcModel {
    fn default() -> Self {
        Self::new()
    }
}

impl Document for CalcModel {
    fn title(&self) -> String {
        self.title.read().clone()
    }

    fn document_type(&self) -> DocumentType {
        DocumentType::Calc
    }

    fn path(&self) -> Option<PathBuf> {
        self.path.read().clone()
    }

    fn set_path(&mut self, path: PathBuf) {
        *self.path.write() = Some(path.clone());
        *self.title.write() = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled")
            .to_string();
    }

    fn is_modified(&self) -> bool {
        *self.modified.read()
    }

    fn save(&mut self) -> Result<(), anyhow::Error> {
        if let Some(path) = self.path.read().clone() {
            *self.modified.write() = false;
            Ok(())
        } else {
            Err(anyhow::anyhow!("No path set for document"))
        }
    }

    fn save_as(&mut self, path: PathBuf) -> Result<(), anyhow::Error> {
        self.set_path(path);
        *self.modified.write() = false;
        Ok(())
    }

    fn export_pdf(&self, path: PathBuf) -> Result<(), anyhow::Error> {
        Err(anyhow::anyhow!("PDF export not implemented for Calc"))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}