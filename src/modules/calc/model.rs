use crate::core::{Document, DocumentType};
#[cfg(feature = "xlsx")]
use crate::modules::calc::xlsx_import_export::import_xlsx;
use chrono::{Datelike, Local, NaiveDate, Timelike};
use parking_lot::RwLock;
use rand::Rng;
use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

// Chart module
pub mod chart;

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
    // Charts
    charts: RwLock<HashMap<String, Arc<RwLock<chart::Chart>>>>,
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
            charts: RwLock::new(HashMap::new()),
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

        // Math & Trigonometry
        match func.as_str() {
            "SUM" => Self::func_sum(&evaluated_args),
            "SUMIF" => Self::func_sumif(&evaluated_args, sheet),
            "SUMIFS" => Self::func_sumifs(&evaluated_args, sheet),
            "AVERAGE" => Self::func_average(&evaluated_args),
            "AVERAGEIF" => Self::func_averageif(&evaluated_args, sheet),
            "AVERAGEIFS" => Self::func_averageifs(&evaluated_args, sheet),
            "COUNT" => Self::func_count(&evaluated_args),
            "COUNTA" => Self::func_counta(&evaluated_args),
            "COUNTBLANK" => Self::func_countblank(&evaluated_args),
            "COUNTIF" => Self::func_countif(&evaluated_args, sheet),
            "COUNTIFS" => Self::func_countifs(&evaluated_args, sheet),
            "MAX" => Self::func_max(&evaluated_args),
            "MIN" => Self::func_min(&evaluated_args),
            "MAXIFS" => Self::func_maxifs(&evaluated_args, sheet),
            "MINIFS" => Self::func_minifs(&evaluated_args, sheet),
            "MEDIAN" => Self::func_median(&evaluated_args),
            "MODE" => Self::func_mode(&evaluated_args),
            "STDEV" | "STDEV.S" => Self::func_stdev(&evaluated_args),
            "STDEVP" | "STDEV.P" => Self::func_stdevp(&evaluated_args),
            "VAR" | "VAR.S" => Self::func_var(&evaluated_args),
            "VARP" | "VAR.P" => Self::func_varp(&evaluated_args),
            "ABS" => Self::func_abs(&evaluated_args),
            "ROUND" => Self::func_round(&evaluated_args),
            "ROUNDUP" => Self::func_roundup(&evaluated_args),
            "ROUNDDOWN" => Self::func_rounddown(&evaluated_args),
            "INT" => Self::func_int(&evaluated_args),
            "CEILING" => Self::func_ceiling(&evaluated_args),
            "FLOOR" => Self::func_floor(&evaluated_args),
            "MROUND" => Self::func_mround(&evaluated_args),
            "MOD" => Self::func_mod(&evaluated_args),
            "POWER" => Self::func_power(&evaluated_args),
            "SQRT" => Self::func_sqrt(&evaluated_args),
            "EXP" => Self::func_exp(&evaluated_args),
            "LN" => Self::func_ln(&evaluated_args),
            "LOG" => Self::func_log(&evaluated_args),
            "LOG10" => Self::func_log10(&evaluated_args),
            "SIN" => Self::func_sin(&evaluated_args),
            "COS" => Self::func_cos(&evaluated_args),
            "TAN" => Self::func_tan(&evaluated_args),
            "ASIN" => Self::func_asin(&evaluated_args),
            "ACOS" => Self::func_acos(&evaluated_args),
            "ATAN" => Self::func_atan(&evaluated_args),
            "PI" => Self::func_pi(&evaluated_args),
            "DEGREES" => Self::func_degrees(&evaluated_args),
            "RADIANS" => Self::func_radians(&evaluated_args),
            "RAND" => Self::func_rand(&evaluated_args),
            "RANDBETWEEN" => Self::func_randbetween(&evaluated_args),
            "SIGN" => Self::func_sign(&evaluated_args),
            "EVEN" => Self::func_even(&evaluated_args),
            "ODD" => Self::func_odd(&evaluated_args),
            "GCD" => Self::func_gcd(&evaluated_args),
            "LCM" => Self::func_lcm(&evaluated_args),
            "PRODUCT" => Self::func_product(&evaluated_args),
            "SUMPRODUCT" => Self::func_sumproduct(&evaluated_args, sheet),
            "SUMSQ" => Self::func_sumsq(&evaluated_args),
            "SUBTOTAL" => Self::func_subtotal(&evaluated_args, sheet),
            "AGGREGATE" => Self::func_aggregate(&evaluated_args, sheet),

            // Statistical
            "STANDARDIZE" => Self::func_standardize(&evaluated_args),
            "NORMDIST" | "NORM.DIST" => Self::func_normdist(&evaluated_args),
            "NORMINV" | "NORM.INV" => Self::func_norminv(&evaluated_args),
            "NORMSDIST" | "NORM.S.DIST" => Self::func_normsdist(&evaluated_args),
            "NORMSINV" | "NORM.S.INV" => Self::func_normsinv(&evaluated_args),
            "TDIST" | "T.DIST" => Self::func_tdist(&evaluated_args),
            "TINV" | "T.INV" => Self::func_tinv(&evaluated_args),
            "FDIST" | "F.DIST" => Self::func_fdist(&evaluated_args),
            "FINV" | "F.INV" => Self::func_finv(&evaluated_args),
            "CHIDIST" | "CHISQ.DIST" => Self::func_chidist(&evaluated_args),
            "CHIINV" | "CHISQ.INV" => Self::func_chiinv(&evaluated_args),
            "BETADIST" | "BETA.DIST" => Self::func_betadist(&evaluated_args),
            "BETAINV" | "BETA.INV" => Self::func_betainv(&evaluated_args),
            "GAMMADIST" | "GAMMA.DIST" => Self::func_gammadist(&evaluated_args),
            "GAMMAINV" | "GAMMA.INV" => Self::func_gammainv(&evaluated_args),
            "EXPONDIST" | "EXPON.DIST" => Self::func_expondist(&evaluated_args),
            "POISSON" | "POISSON.DIST" => Self::func_poisson(&evaluated_args),
            "BINOMDIST" | "BINOM.DIST" => Self::func_binomdist(&evaluated_args),
            "NEGBINOMDIST" | "NEGBINOM.DIST" => Self::func_negbinomdist(&evaluated_args),
            "WEIBULL" | "WEIBULL.DIST" => Self::func_weibull(&evaluated_args),
            "LOGNORMDIST" | "LOGNORM.DIST" => Self::func_lognormdist(&evaluated_args),
            "LOGINV" | "LOGNORM.INV" => Self::func_loginv(&evaluated_args),
            "CORREL" => Self::func_correl(&evaluated_args, sheet),
            "PEARSON" => Self::func_pearson(&evaluated_args, sheet),
            "RSQ" => Self::func_rsq(&evaluated_args, sheet),
            "SLOPE" => Self::func_slope(&evaluated_args, sheet),
            "INTERCEPT" => Self::func_intercept(&evaluated_args, sheet),
            "FORECAST" => Self::func_forecast(&evaluated_args, sheet),
            "TREND" => Self::func_trend(&evaluated_args, sheet),
            "GROWTH" => Self::func_growth(&evaluated_args, sheet),
            "LINEST" => Self::func_linest(&evaluated_args, sheet),
            "LOGEST" => Self::func_logest(&evaluated_args, sheet),
            "PERCENTILE" | "PERCENTILE.INC" => Self::func_percentile(&evaluated_args),
            "PERCENTILE.EXC" => Self::func_percentile_exc(&evaluated_args),
            "QUARTILE" | "QUARTILE.INC" => Self::func_quartile(&evaluated_args),
            "QUARTILE.EXC" => Self::func_quartile_exc(&evaluated_args),
            "RANK" | "RANK.EQ" => Self::func_rank(&evaluated_args),
            "RANK.AVG" => Self::func_rank_avg(&evaluated_args),
            "PERCENTRANK" | "PERCENTRANK.INC" => Self::func_percentrank(&evaluated_args),
            "PERCENTRANK.EXC" => Self::func_percentrank_exc(&evaluated_args),

            // Logical
            "IF" => Self::func_if(&evaluated_args),
            "IFS" => Self::func_ifs(&evaluated_args),
            "IFERROR" => Self::func_iferror(&evaluated_args),
            "IFNA" => Self::func_ifna(&evaluated_args),
            "AND" => Self::func_and(&evaluated_args),
            "OR" => Self::func_or(&evaluated_args),
            "NOT" => Self::func_not(&evaluated_args),
            "TRUE" => CellValue::Boolean(true),
            "FALSE" => CellValue::Boolean(false),
            "XOR" => Self::func_xor(&evaluated_args),
            "SWITCH" => Self::func_switch(&evaluated_args),

            // Text
            "CONCAT" | "CONCATENATE" => Self::func_concat(&evaluated_args),
            "TEXTJOIN" => Self::func_textjoin(&evaluated_args),
            "LEFT" => Self::func_left(&evaluated_args),
            "RIGHT" => Self::func_right(&evaluated_args),
            "MID" => Self::func_mid(&evaluated_args),
            "LEN" => Self::func_len(&evaluated_args),
            "TRIM" => Self::func_trim(&evaluated_args),
            "UPPER" => Self::func_upper(&evaluated_args),
            "LOWER" => Self::func_lower(&evaluated_args),
            "PROPER" => Self::func_proper(&evaluated_args),
            "CLEAN" => Self::func_clean(&evaluated_args),
            "EXACT" => Self::func_exact(&evaluated_args),
            "FIND" => Self::func_find(&evaluated_args),
            "SEARCH" => Self::func_search(&evaluated_args),
            "REPLACE" => Self::func_replace(&evaluated_args),
            "SUBSTITUTE" => Self::func_substitute(&evaluated_args),
            "REPT" => Self::func_rept(&evaluated_args),
            "TEXT" => Self::func_text(&evaluated_args),
            "VALUE" => Self::func_value(&evaluated_args),
            "NUMBERVALUE" => Self::func_numbervalue(&evaluated_args),
            "DOLLAR" => Self::func_dollar(&evaluated_args),
            "FIXED" => Self::func_fixed(&evaluated_args),
            "CODE" => Self::func_code(&evaluated_args),
            "CHAR" => Self::func_char(&evaluated_args),
            "UNICODE" => Self::func_unicode(&evaluated_args),
            "UNICHAR" => Self::func_unichar(&evaluated_args),
            "BAHTTEXT" => Self::func_bahttext(&evaluated_args),
            "T" => Self::func_t(&evaluated_args),
            "N" => Self::func_n(&evaluated_args),

            // Date & Time
            "NOW" | "TODAY" => Self::func_now(&evaluated_args),
            "DATE" => Self::func_date(&evaluated_args),
            "DATEVALUE" => Self::func_datevalue(&evaluated_args),
            "TIME" => Self::func_time(&evaluated_args),
            "TIMEVALUE" => Self::func_timevalue(&evaluated_args),
            "YEAR" => Self::func_year(&evaluated_args),
            "MONTH" => Self::func_month(&evaluated_args),
            "DAY" => Self::func_day(&evaluated_args),
            "HOUR" => Self::func_hour(&evaluated_args),
            "MINUTE" => Self::func_minute(&evaluated_args),
            "SECOND" => Self::func_second(&evaluated_args),
            "WEEKDAY" => Self::func_weekday(&evaluated_args),
            "WEEKNUM" => Self::func_weeknum(&evaluated_args),
            "ISOWEEKNUM" => Self::func_isoweeknum(&evaluated_args),
            "EOMONTH" => Self::func_eomonth(&evaluated_args),
            "EDATE" => Self::func_edate(&evaluated_args),
            "DATEDIF" => Self::func_datedif(&evaluated_args),
            "DAYS" => Self::func_days(&evaluated_args),
            "DAYS360" => Self::func_days360(&evaluated_args),
            "NETWORKDAYS" => Self::func_networkdays(&evaluated_args),
            "NETWORKDAYS.INTL" => Self::func_networkdays_intl(&evaluated_args),
            "WORKDAY" => Self::func_workday(&evaluated_args),
            "WORKDAY.INTL" => Self::func_workday_intl(&evaluated_args),
            "YEARFRAC" => Self::func_yearfrac(&evaluated_args),

            // Lookup & Reference
            "VLOOKUP" => Self::func_vlookup(&evaluated_args, sheet),
            "HLOOKUP" => Self::func_hlookup(&evaluated_args, sheet),
            "XLOOKUP" => Self::func_xlookup(&evaluated_args, sheet),
            "INDEX" => Self::func_index(&evaluated_args, sheet),
            "MATCH" => Self::func_match(&evaluated_args, sheet),
            "XMATCH" => Self::func_xmatch(&evaluated_args, sheet),
            "LOOKUP" => Self::func_lookup(&evaluated_args, sheet),
            "CHOOSE" => Self::func_choose(&evaluated_args),
            "OFFSET" => Self::func_offset(&evaluated_args, sheet),
            "INDIRECT" => Self::func_indirect(&evaluated_args, sheet),
            "ADDRESS" => Self::func_address(&evaluated_args),
            "ROW" => Self::func_row(&evaluated_args),
            "COLUMN" => Self::func_column(&evaluated_args),
            "ROWS" => Self::func_rows(&evaluated_args),
            "COLUMNS" => Self::func_columns(&evaluated_args),
            "AREAS" => Self::func_areas(&evaluated_args),
            "TRANSPOSE" => Self::func_transpose(&evaluated_args, sheet),
            "SORT" => Self::func_sort(&evaluated_args, sheet),
            "SORTBY" => Self::func_sortby(&evaluated_args, sheet),
            "FILTER" => Self::func_filter(&evaluated_args, sheet),
            "UNIQUE" => Self::func_unique(&evaluated_args, sheet),
            "SEQUENCE" => Self::func_sequence(&evaluated_args),
            "RANDARRAY" => Self::func_randarray(&evaluated_args),

            // Information
            "ISBLANK" => Self::func_isblank(&evaluated_args),
            "ISERROR" => Self::func_iserror(&evaluated_args),
            "ISERR" => Self::func_iserr(&evaluated_args),
            "ISNA" => Self::func_isna(&evaluated_args),
            "ISNUMBER" => Self::func_isnumber(&evaluated_args),
            "ISTEXT" => Self::func_istext(&evaluated_args),
            "ISLOGICAL" => Self::func_islogical(&evaluated_args),
            "ISREF" => Self::func_isref(&evaluated_args),
            "ISNONTEXT" => Self::func_isnontext(&evaluated_args),
            "ISEVEN" => Self::func_iseven(&evaluated_args),
            "ISODD" => Self::func_isodd(&evaluated_args),
            "ISFORMULA" => Self::func_isformula(&evaluated_args),
            "TYPE" => Self::func_type(&evaluated_args),
            "CELL" => Self::func_cell(&evaluated_args, sheet),
            "INFO" => Self::func_info(&evaluated_args),
            "ERROR.TYPE" => Self::func_errortype(&evaluated_args),
            "NA" => CellValue::Error(CellError::NA),

            // Financial
            "PV" => Self::func_pv(&evaluated_args),
            "FV" => Self::func_fv(&evaluated_args),
            "PMT" => Self::func_pmt(&evaluated_args),
            "NPER" => Self::func_nper(&evaluated_args),
            "RATE" => Self::func_rate(&evaluated_args),
            "NPV" => Self::func_npv(&evaluated_args),
            "IRR" => Self::func_irr(&evaluated_args),
            "XNPV" => Self::func_xnpv(&evaluated_args),
            "XIRR" => Self::func_xirr(&evaluated_args),
            "MIRR" => Self::func_mirr(&evaluated_args),
            "PPMT" => Self::func_ppmt(&evaluated_args),
            "IPMT" => Self::func_ipmt(&evaluated_args),
            "CUMPRINC" => Self::func_cumprinc(&evaluated_args),
            "CUMIPMT" => Self::func_cumipmt(&evaluated_args),
            "DB" => Self::func_db(&evaluated_args),
            "DDB" => Self::func_ddb(&evaluated_args),
            "SLN" => Self::func_sln(&evaluated_args),
            "SYD" => Self::func_syd(&evaluated_args),
            "VDB" => Self::func_vdb(&evaluated_args),
            "AMORDEGRC" => Self::func_amordegrc(&evaluated_args),
            "AMORLINC" => Self::func_amorlinc(&evaluated_args),
            "ACCRINT" => Self::func_accrint(&evaluated_args),
            "ACCRINTM" => Self::func_accrintm(&evaluated_args),
            "COUPDAYBS" => Self::func_coupdaybs(&evaluated_args),
            "COUPDAYS" => Self::func_coupdays(&evaluated_args),
            "COUPDAYSNC" => Self::func_coupdaysnc(&evaluated_args),
            "COUPNCD" => Self::func_coupncd(&evaluated_args),
            "COUPNUM" => Self::func_coupnum(&evaluated_args),
            "COUPPCD" => Self::func_couppcd(&evaluated_args),
            "DISC" => Self::func_disc(&evaluated_args),
            "DURATION" => Self::func_duration(&evaluated_args),
            "EFFECT" => Self::func_effect(&evaluated_args),
            "INTRATE" => Self::func_intrate(&evaluated_args),
            "MDURATION" => Self::func_mduration(&evaluated_args),
            "NOMINAL" => Self::func_nominal(&evaluated_args),
            "ODDFPRICE" => Self::func_oddfprice(&evaluated_args),
            "ODDFYIELD" => Self::func_oddfyield(&evaluated_args),
            "ODDLPRICE" => Self::func_oddlprice(&evaluated_args),
            "ODDLYIELD" => Self::func_oddlyield(&evaluated_args),
            "PRICE" => Self::func_price(&evaluated_args),
            "PRICEDISC" => Self::func_pricedisc(&evaluated_args),
            "PRICEMAT" => Self::func_pricemat(&evaluated_args),
            "RECEIVED" => Self::func_received(&evaluated_args),
            "YIELD" => Self::func_yield(&evaluated_args),
            "YIELDDISC" => Self::func_yielddisc(&evaluated_args),
            "YIELDMAT" => Self::func_yieldmat(&evaluated_args),
            "TBILLEQ" => Self::func_tbilleq(&evaluated_args),
            "TBILLPRICE" => Self::func_tbillprice(&evaluated_args),
            "TBILLYIELD" => Self::func_tbillyield(&evaluated_args),

            // Engineering
            "CONVERT" => Self::func_convert(&evaluated_args),
            "COMPLEX" => Self::func_complex(&evaluated_args),
            "IMABS" => Self::func_imabs(&evaluated_args),
            "IMAGINARY" => Self::func_imaginary(&evaluated_args),
            "IMARGUMENT" => Self::func_imargument(&evaluated_args),
            "IMCONJUGATE" => Self::func_imconjugate(&evaluated_args),
            "IMCOS" => Self::func_imcos(&evaluated_args),
            "IMCOSH" => Self::func_imcosh(&evaluated_args),
            "IMCOT" => Self::func_imcot(&evaluated_args),
            "IMCSC" => Self::func_imcsc(&evaluated_args),
            "IMCSCH" => Self::func_imcsch(&evaluated_args),
            "IMDIV" => Self::func_imdiv(&evaluated_args),
            "IMEXP" => Self::func_imexp(&evaluated_args),
            "IMLN" => Self::func_imln(&evaluated_args),
            "IMLOG10" => Self::func_imlog10(&evaluated_args),
            "IMLOG2" => Self::func_imlog2(&evaluated_args),
            "IMPOWER" => Self::func_impower(&evaluated_args),
            "IMPRODUCT" => Self::func_improduct(&evaluated_args),
            "IMREAL" => Self::func_imreal(&evaluated_args),
            "IMSEC" => Self::func_imsec(&evaluated_args),
            "IMSECH" => Self::func_imsech(&evaluated_args),
            "IMSIN" => Self::func_imsin(&evaluated_args),
            "IMSINH" => Self::func_imsinh(&evaluated_args),
            "IMSQRT" => Self::func_imsqrt(&evaluated_args),
            "IMSUB" => Self::func_imsub(&evaluated_args),
            "IMSUM" => Self::func_imsum(&evaluated_args),
            "IMTAN" => Self::func_imtan(&evaluated_args),
            "BESSELI" => Self::func_besseli(&evaluated_args),
            "BESSELJ" => Self::func_besselj(&evaluated_args),
            "BESSELK" => Self::func_besselk(&evaluated_args),
            "BESSELY" => Self::func_bessely(&evaluated_args),
            "DELTA" => Self::func_delta(&evaluated_args),
            "ERF" => Self::func_erf(&evaluated_args),
            "ERFC" => Self::func_erfc(&evaluated_args),
            "ERFC.PRECISE" => Self::func_erfc_precise(&evaluated_args),
            "ERF.PRECISE" => Self::func_erf_precise(&evaluated_args),
            "GESTEP" => Self::func_gestep(&evaluated_args),
            "HEX2BIN" => Self::func_hex2bin(&evaluated_args),
            "HEX2DEC" => Self::func_hex2dec(&evaluated_args),
            "HEX2OCT" => Self::func_hex2oct(&evaluated_args),
            "OCT2BIN" => Self::func_oct2bin(&evaluated_args),
            "OCT2DEC" => Self::func_oct2dec(&evaluated_args),
            "OCT2HEX" => Self::func_oct2hex(&evaluated_args),
            "BIN2DEC" => Self::func_bin2dec(&evaluated_args),
            "BIN2HEX" => Self::func_bin2hex(&evaluated_args),
            "BIN2OCT" => Self::func_bin2oct(&evaluated_args),
            "DEC2BIN" => Self::func_dec2bin(&evaluated_args),
            "DEC2HEX" => Self::func_dec2hex(&evaluated_args),
            "DEC2OCT" => Self::func_dec2oct(&evaluated_args),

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

    // ========== MATH & TRIGONOMETRY FUNCTIONS ==========

    fn func_sum(args: &[CellValue]) -> CellValue {
        let mut sum = 0.0;
        for arg in args {
            sum += arg.as_number().unwrap_or(0.0);
        }
        CellValue::Number(sum)
    }

    fn func_average(args: &[CellValue]) -> CellValue {
        let nums: Vec<f64> = args.iter().filter_map(|v| v.as_number()).collect();
        if nums.is_empty() { return CellValue::Error(CellError::DivZero); }
        CellValue::Number(nums.iter().sum::<f64>() / nums.len() as f64)
    }

    fn func_count(args: &[CellValue]) -> CellValue {
        let count = args.iter().filter(|v| v.as_number().is_some()).count();
        CellValue::Number(count as f64)
    }

    fn func_counta(args: &[CellValue]) -> CellValue {
        let count = args.iter().filter(|v| !v.is_empty()).count();
        CellValue::Number(count as f64)
    }

    fn func_countblank(args: &[CellValue]) -> CellValue {
        let count = args.iter().filter(|v| v.is_empty()).count();
        CellValue::Number(count as f64)
    }

    fn func_max(args: &[CellValue]) -> CellValue {
        let nums: Vec<f64> = args.iter().filter_map(|v| v.as_number()).collect();
        if nums.is_empty() { return CellValue::Error(CellError::Num); }
        CellValue::Number(nums.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b)))
    }

    fn func_min(args: &[CellValue]) -> CellValue {
        let nums: Vec<f64> = args.iter().filter_map(|v| v.as_number()).collect();
        if nums.is_empty() { return CellValue::Error(CellError::Num); }
        CellValue::Number(nums.iter().fold(f64::INFINITY, |a, &b| a.min(b)))
    }

    fn func_abs(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).abs())
    }

    fn func_round(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let digits = args.get(1).and_then(|v| v.as_number()).unwrap_or(0.0) as i32;
        let val = args[0].as_number().unwrap_or(0.0);
        let factor = 10.0_f64.powi(digits);
        CellValue::Number((val * factor).round() / factor)
    }

    fn func_roundup(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let digits = args.get(1).and_then(|v| v.as_number()).unwrap_or(0.0) as i32;
        let val = args[0].as_number().unwrap_or(0.0);
        let factor = 10.0_f64.powi(digits);
        CellValue::Number(if val >= 0.0 {
            (val * factor).ceil() / factor
        } else {
            (val * factor).floor() / factor
        })
    }

    fn func_rounddown(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let digits = args.get(1).and_then(|v| v.as_number()).unwrap_or(0.0) as i32;
        let val = args[0].as_number().unwrap_or(0.0);
        let factor = 10.0_f64.powi(digits);
        CellValue::Number(if val >= 0.0 {
            (val * factor).floor() / factor
        } else {
            (val * factor).ceil() / factor
        })
    }

    fn func_int(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).floor())
    }

    fn func_ceiling(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        let significance = args[1].as_number().unwrap_or(1.0);
        if significance == 0.0 { return CellValue::Error(CellError::DivZero); }
        CellValue::Number((val / significance).ceil() * significance)
    }

    fn func_floor(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        let significance = args[1].as_number().unwrap_or(1.0);
        if significance == 0.0 { return CellValue::Error(CellError::DivZero); }
        CellValue::Number((val / significance).floor() * significance)
    }

    fn func_mround(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        let multiple = args[1].as_number().unwrap_or(1.0);
        if multiple == 0.0 { return CellValue::Error(CellError::DivZero); }
        CellValue::Number((val / multiple).round() * multiple)
    }

    fn func_mod(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let number = args[0].as_number().unwrap_or(0.0);
        let divisor = args[1].as_number().unwrap_or(0.0);
        if divisor == 0.0 { return CellValue::Error(CellError::DivZero); }
        CellValue::Number(number % divisor)
    }

    fn func_power(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let base = args[0].as_number().unwrap_or(0.0);
        let exponent = args[1].as_number().unwrap_or(0.0);
        CellValue::Number(base.powf(exponent))
    }

    fn func_sqrt(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        if val < 0.0 { return CellValue::Error(CellError::Num); }
        CellValue::Number(val.sqrt())
    }

    fn func_exp(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).exp())
    }

    fn func_ln(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        if val <= 0.0 { return CellValue::Error(CellError::Num); }
        CellValue::Number(val.ln())
    }

    fn func_log(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        let base = args.get(1).and_then(|v| v.as_number()).unwrap_or(10.0);
        if val <= 0.0 || base <= 0.0 { return CellValue::Error(CellError::Num); }
        CellValue::Number(val.log(base))
    }

    fn func_log10(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        if val <= 0.0 { return CellValue::Error(CellError::Num); }
        CellValue::Number(val.log10())
    }

    fn func_sin(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).sin())
    }

    fn func_cos(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).cos())
    }

    fn func_tan(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).tan())
    }

    fn func_asin(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        if val < -1.0 || val > 1.0 { return CellValue::Error(CellError::Num); }
        CellValue::Number(val.asin())
    }

    fn func_acos(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        if val < -1.0 || val > 1.0 { return CellValue::Error(CellError::Num); }
        CellValue::Number(val.acos())
    }

    fn func_atan(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).atan())
    }

    fn func_pi(_args: &[CellValue]) -> CellValue {
        CellValue::Number(std::f64::consts::PI)
    }

    fn func_degrees(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).to_degrees())
    }

    fn func_radians(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_number().unwrap_or(0.0).to_radians())
    }

    fn func_rand(_args: &[CellValue]) -> CellValue {
        use rand::Rng;
        CellValue::Number(rand::thread_rng().gen::<f64>())
    }

    fn func_randbetween(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        use rand::Rng;
        let bottom = args[0].as_number().unwrap_or(0.0) as i64;
        let top = args[1].as_number().unwrap_or(1.0) as i64;
        if bottom > top { return CellValue::Error(CellError::Num); }
        CellValue::Number(rand::thread_rng().gen_range(bottom..=top) as f64)
    }

    fn func_sign(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        CellValue::Number(if val > 0.0 { 1.0 } else if val < 0.0 { -1.0 } else { 0.0 })
    }

    fn func_even(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        CellValue::Number(if val >= 0.0 { val.ceil() } else { val.floor() }.ceil() / 2.0 * 2.0)
    }

    fn func_odd(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let val = args[0].as_number().unwrap_or(0.0);
        let rounded = if val >= 0.0 { val.ceil() } else { val.floor() };
        let result = if rounded as i64 % 2 == 0 { rounded + (if val >= 0.0 { 1.0 } else { -1.0 }) } else { rounded };
        CellValue::Number(result)
    }

    fn func_gcd(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let mut result = args[0].as_number().unwrap_or(0.0) as i64;
        for arg in &args[1..] {
            let mut b = arg.as_number().unwrap_or(0.0) as i64;
            while b != 0 {
                let temp = b;
                b = result % b;
                result = temp;
            }
        }
        CellValue::Number(result as f64)
    }

    fn func_lcm(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let mut result = args[0].as_number().unwrap_or(0.0) as i64;
        for arg in &args[1..] {
            let b = arg.as_number().unwrap_or(0.0) as i64;
            let mut a = result;
            let mut temp_b = b;
            while temp_b != 0 {
                let temp = temp_b;
                temp_b = a % temp_b;
                a = temp;
            }
            result = (result * b) / a;
        }
        CellValue::Number(result as f64)
    }

    fn func_product(args: &[CellValue]) -> CellValue {
        let mut prod = 1.0;
        for arg in args {
            prod *= arg.as_number().unwrap_or(0.0);
        }
        CellValue::Number(prod)
    }

    fn func_sumsq(args: &[CellValue]) -> CellValue {
        let mut sum = 0.0;
        for arg in args {
            if let Some(n) = arg.as_number() {
                sum += n * n;
            }
        }
        CellValue::Number(sum)
    }

    // Placeholder implementations for complex functions
    fn func_sumif(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_sumifs(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_averageif(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_averageifs(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_countif(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_countifs(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_maxifs(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_minifs(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_median(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_mode(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_stdev(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_stdevp(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_var(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_varp(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_standardize(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_normdist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_norminv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_normsdist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_normsinv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_tdist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_tinv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_fdist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_finv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_chidist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_chiinv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_betadist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_betainv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_gammadist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_gammainv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_expondist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_poisson(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_binomdist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_negbinomdist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_weibull(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_lognormdist(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_loginv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_correl(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_pearson(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_rsq(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_slope(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_intercept(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_forecast(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_trend(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_growth(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_linest(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_logest(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_percentile(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_percentile_exc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_quartile(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_quartile_exc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_rank(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_rank_avg(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_percentrank(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_percentrank_exc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }

    // Logical
    fn func_if(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let cond = args[0].as_number().unwrap_or(0.0) != 0.0;
        if cond { args[1].clone() } else { args[2].clone() }
    }

    fn func_ifs(args: &[CellValue]) -> CellValue {
        if args.len() % 2 != 0 { return CellValue::Error(CellError::Value); }
        for i in (0..args.len()).step_by(2) {
            let cond = args[i].as_number().unwrap_or(0.0) != 0.0;
            if cond { return args[i + 1].clone(); }
        }
        CellValue::Error(CellError::NA)
    }

    fn func_iferror(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        if matches!(args[0], CellValue::Error(_)) { args[1].clone() } else { args[0].clone() }
    }

    fn func_ifna(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        if matches!(args[0], CellValue::Error(CellError::NA)) { args[1].clone() } else { args[0].clone() }
    }

    fn func_and(args: &[CellValue]) -> CellValue {
        let result = args.iter().all(|v| v.as_number().unwrap_or(0.0) != 0.0);
        CellValue::Boolean(result)
    }

    fn func_or(args: &[CellValue]) -> CellValue {
        let result = args.iter().any(|v| v.as_number().unwrap_or(0.0) != 0.0);
        CellValue::Boolean(result)
    }

    fn func_not(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(args[0].as_number().unwrap_or(0.0) == 0.0)
    }

    fn func_xor(args: &[CellValue]) -> CellValue {
        let count = args.iter().filter(|v| v.as_number().unwrap_or(0.0) != 0.0).count();
        CellValue::Boolean(count % 2 == 1)
    }

    fn func_switch(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let expr = &args[0];
        for i in (1..args.len() - 1).step_by(2) {
            if expr.as_text() == args[i].as_text() {
                return args[i + 1].clone();
            }
        }
        if args.len() % 2 == 0 {
            args.last().unwrap().clone()
        } else {
            CellValue::Error(CellError::NA)
        }
    }

    // Text
    fn func_concat(args: &[CellValue]) -> CellValue {
        let text: String = args.iter().map(|v| v.as_text()).collect();
        CellValue::Text(text)
    }

    fn func_textjoin(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let delimiter = args[0].as_text();
        let ignore_empty = args.get(1).and_then(|v| v.as_number()).unwrap_or(1.0) != 0.0;
        let parts: Vec<String> = args[2..].iter()
            .filter(|v| !ignore_empty || !v.is_empty())
            .map(|v| v.as_text())
            .collect();
        CellValue::Text(parts.join(&delimiter))
    }

    fn func_left(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        let n = args[1].as_number().unwrap_or(0.0) as usize;
        CellValue::Text(text.chars().take(n).collect())
    }

    fn func_right(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        let n = args[1].as_number().unwrap_or(0.0) as usize;
        CellValue::Text(text.chars().rev().take(n).collect::<String>().chars().rev().collect())
    }

    fn func_mid(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        let start = args[1].as_number().unwrap_or(1.0) as usize;
        let len = args[2].as_number().unwrap_or(0.0) as usize;
        if start == 0 { return CellValue::Text(String::new()); }
        CellValue::Text(text.chars().skip(start - 1).take(len).collect())
    }

    fn func_len(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Number(args[0].as_text().len() as f64)
    }

    fn func_trim(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Text(args[0].as_text().trim().to_string())
    }

    fn func_upper(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Text(args[0].as_text().to_uppercase())
    }

    fn func_lower(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Text(args[0].as_text().to_lowercase())
    }

    fn func_proper(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        let result: String = text.split_whitespace()
            .map(|w| {
                let mut chars = w.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().chain(chars.map(|c| c.to_lowercase())).collect(),
                    None => String::new(),
                }
            })
            .collect::<Vec<String>>()
            .join(" ");
        CellValue::Text(result)
    }

    fn func_clean(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        CellValue::Text(text.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect())
    }

    fn func_exact(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(args[0].as_text() == args[1].as_text())
    }

    fn func_find(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let find_text = args[0].as_text();
        let within_text = args[1].as_text();
        let start = args.get(2).and_then(|v| v.as_number()).unwrap_or(1.0) as usize;
        if start == 0 { return CellValue::Error(CellError::Value); }
        let pos = within_text[start - 1..].find(&find_text);
        match pos {
            Some(p) => CellValue::Number((p + start) as f64),
            None => CellValue::Error(CellError::Value),
        }
    }

    fn func_search(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let find_text = args[0].as_text().to_lowercase();
        let within_text = args[1].as_text().to_lowercase();
        let start = args.get(2).and_then(|v| v.as_number()).unwrap_or(1.0) as usize;
        if start == 0 { return CellValue::Error(CellError::Value); }
        let pos = within_text[start - 1..].find(&find_text);
        match pos {
            Some(p) => CellValue::Number((p + start) as f64),
            None => CellValue::Error(CellError::Value),
        }
    }

    fn func_replace(args: &[CellValue]) -> CellValue {
        if args.len() < 4 { return CellValue::Error(CellError::Value); }
        let old_text = args[0].as_text();
        let start = args[1].as_number().unwrap_or(1.0) as usize;
        let num_chars = args[2].as_number().unwrap_or(0.0) as usize;
        let new_text = args[3].as_text();
        if start == 0 { return CellValue::Error(CellError::Value); }
        let mut chars: Vec<char> = old_text.chars().collect();
        if start - 1 < chars.len() {
            let end = (start - 1 + num_chars).min(chars.len());
            chars.splice(start - 1..end, new_text.chars());
        }
        CellValue::Text(chars.into_iter().collect())
    }

    fn func_substitute(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        let old_text = args[1].as_text();
        let new_text = args[2].as_text();
        let instance = args.get(3).and_then(|v| v.as_number()).unwrap_or(0.0) as usize;
        if instance == 0 {
            CellValue::Text(text.replace(&old_text, &new_text))
        } else {
            let mut count = 0;
            let mut result = String::new();
            let mut last_end = 0;
            for (start, _) in text.match_indices(&old_text) {
                count += 1;
                if count == instance {
                    result.push_str(&text[last_end..start]);
                    result.push_str(&new_text);
                    last_end = start + old_text.len();
                    result.push_str(&text[last_end..]);
                    return CellValue::Text(result);
                }
            }
            CellValue::Text(text)
        }
    }

    fn func_rept(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        let times = args[1].as_number().unwrap_or(0.0) as usize;
        CellValue::Text(text.repeat(times))
    }

    fn func_text(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        let value = args[0].as_number().unwrap_or(0.0);
        let format = args[1].as_text();
        // Simplified formatting
        CellValue::Text(format!("{}", value))
    }

    fn func_value(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        match text.parse::<f64>() {
            Ok(n) => CellValue::Number(n),
            Err(_) => CellValue::Error(CellError::Value),
        }
    }

    fn func_numbervalue(args: &[CellValue]) -> CellValue {
        Self::func_value(args)
    }

    fn func_dollar(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let value = args[0].as_number().unwrap_or(0.0);
        let decimals = args.get(1).and_then(|v| v.as_number()).unwrap_or(2.0) as usize;
        CellValue::Text(format!("${:.prec$}", value, prec = decimals))
    }

    fn func_fixed(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let value = args[0].as_number().unwrap_or(0.0);
        let decimals = args.get(1).and_then(|v| v.as_number()).unwrap_or(2.0) as usize;
        let no_commas = args.get(2).and_then(|v| v.as_number()).unwrap_or(0.0) != 0.0;
        let formatted = if no_commas {
            format!("{:.prec$}", value, prec = decimals)
        } else {
            // Add commas for thousands
            let s = format!("{:.prec$}", value, prec = decimals);
            let parts: Vec<&str> = s.split('.').collect();
            let int_part = parts[0];
            let mut with_commas = String::new();
            for (i, c) in int_part.chars().rev().enumerate() {
                if i > 0 && i % 3 == 0 {
                    with_commas.push(',');
                }
                with_commas.push(c);
            }
            let int_part: String = with_commas.chars().rev().collect();
            if parts.len() > 1 {
                format!("{}.{}", int_part, parts[1])
            } else {
                int_part
            }
        };
        CellValue::Text(formatted)
    }

    fn func_code(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let text = args[0].as_text();
        if let Some(c) = text.chars().next() {
            CellValue::Number(c as u32 as f64)
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_char(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let num = args[0].as_number().unwrap_or(0.0) as u32;
        if let Some(c) = char::from_u32(num) {
            CellValue::Text(c.to_string())
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_unicode(args: &[CellValue]) -> CellValue {
        Self::func_code(args)
    }

    fn func_unichar(args: &[CellValue]) -> CellValue {
        Self::func_char(args)
    }

    fn func_bahttext(_args: &[CellValue]) -> CellValue {
        CellValue::Error(CellError::Name) // Thai baht text not implemented
    }

    fn func_t(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Text(String::new()); }
        if matches!(args[0], CellValue::Text(_)) {
            args[0].clone()
        } else {
            CellValue::Text(String::new())
        }
    }

    fn func_n(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Number(0.0); }
        match &args[0] {
            CellValue::Number(n) => CellValue::Number(*n),
            CellValue::Boolean(b) => CellValue::Number(if *b { 1.0 } else { 0.0 }),
            CellValue::Error(e) => args[0].clone(),
            _ => CellValue::Number(0.0),
        }
    }

    // Date & Time
    fn func_now(_args: &[CellValue]) -> CellValue {
        let now = Local::now();
        // Excel serial date: days since 1900-01-01
        let days = now.timestamp() as f64 / 86400.0 + 25569.0;
        CellValue::Number(days)
    }

    fn func_date(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let year = args[0].as_number().unwrap_or(1900.0) as i32;
        let month = args[1].as_number().unwrap_or(1.0) as u32;
        let day = args[2].as_number().unwrap_or(1.0) as u32;
        if let Some(date) = NaiveDate::from_ymd_opt(year, month, day) {
            let days = date.num_days_from_ce() - NaiveDate::from_ymd_opt(1900, 1, 1).unwrap().num_days_from_ce() + 2;
            CellValue::Number(days as f64)
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_datevalue(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        // Simplified - would need proper date parsing
        CellValue::Error(CellError::Value)
    }

    fn func_time(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let hour = args[0].as_number().unwrap_or(0.0) as u32;
        let minute = args[1].as_number().unwrap_or(0.0) as u32;
        let second = args[2].as_number().unwrap_or(0.0) as u32;
        let total_seconds = (hour * 3600 + minute * 60 + second) as f64;
        CellValue::Number(total_seconds / 86400.0)
    }

    fn func_timevalue(_args: &[CellValue]) -> CellValue {
        CellValue::Error(CellError::Value)
    }

    fn serial_to_date(serial: f64) -> Option<NaiveDate> {
        let base = NaiveDate::from_ymd_opt(1900, 1, 1).unwrap();
        let days = (serial - 2.0) as i64; // Excel 1900 leap year bug adjustment
        base.checked_add_signed(chrono::Duration::days(days))
    }

    fn func_year(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        if let Some(date) = Self::serial_to_date(args[0].as_number().unwrap_or(0.0)) {
            CellValue::Number(date.year() as f64)
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_month(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        if let Some(date) = Self::serial_to_date(args[0].as_number().unwrap_or(0.0)) {
            CellValue::Number(date.month() as f64)
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_day(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        if let Some(date) = Self::serial_to_date(args[0].as_number().unwrap_or(0.0)) {
            CellValue::Number(date.day() as f64)
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_hour(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let serial = args[0].as_number().unwrap_or(0.0);
        let frac = serial - serial.floor();
        CellValue::Number((frac * 24.0).floor())
    }

    fn func_minute(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let serial = args[0].as_number().unwrap_or(0.0);
        let frac = serial - serial.floor();
        CellValue::Number((frac * 1440.0).floor() % 60.0)
    }

    fn func_second(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let serial = args[0].as_number().unwrap_or(0.0);
        let frac = serial - serial.floor();
        CellValue::Number((frac * 86400.0).floor() % 60.0)
    }

    fn func_weekday(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        if let Some(date) = Self::serial_to_date(args[0].as_number().unwrap_or(0.0)) {
            let weekday = date.weekday().number_from_sunday() as f64; // 1=Sunday
            CellValue::Number(weekday)
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_weeknum(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        if let Some(date) = Self::serial_to_date(args[0].as_number().unwrap_or(0.0)) {
            CellValue::Number(date.iso_week().week() as f64)
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_isoweeknum(args: &[CellValue]) -> CellValue {
        Self::func_weeknum(args)
    }

    fn func_eomonth(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        if let Some(date) = Self::serial_to_date(args[0].as_number().unwrap_or(0.0)) {
            let months = args[1].as_number().unwrap_or(0.0) as i32;
            let year = date.year() + months.div_euclid(12);
            let month = ((date.month() as i32 - 1 + months) % 12 + 12) % 12 + 1;
            let last_day = NaiveDate::from_ymd_opt(year, month + 1, 1)
                .or_else(|| NaiveDate::from_ymd_opt(year + 1, 1, 1))
                .map(|d| d - chrono::Duration::days(1))
                .unwrap_or(date);
            let serial = last_day.num_days_from_ce() - NaiveDate::from_ymd_opt(1900, 1, 1).unwrap().num_days_from_ce() + 2;
            CellValue::Number(serial as f64)
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_edate(args: &[CellValue]) -> CellValue {
        if args.len() < 2 { return CellValue::Error(CellError::Value); }
        if let Some(date) = Self::serial_to_date(args[0].as_number().unwrap_or(0.0)) {
            let months = args[1].as_number().unwrap_or(0.0) as i32;
            let year = date.year() + months.div_euclid(12);
            let month = ((date.month() as i32 - 1 + months) % 12 + 12) % 12 + 1;
            let day = date.day().min(
                NaiveDate::from_ymd_opt(year, month, 1)
                    .map(|d| d - chrono::Duration::days(1))
                    .map(|d| d.day())
                    .unwrap_or(date.day())
            );
            if let Some(new_date) = NaiveDate::from_ymd_opt(year, month, day) {
                let serial = new_date.num_days_from_ce() - NaiveDate::from_ymd_opt(1900, 1, 1).unwrap().num_days_from_ce() + 2;
                CellValue::Number(serial as f64)
            } else {
                CellValue::Error(CellError::Value)
            }
        } else {
            CellValue::Error(CellError::Value)
        }
    }

    fn func_datedif(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_days(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_days360(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_networkdays(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_networkdays_intl(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_workday(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_workday_intl(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_yearfrac(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }

    // Lookup & Reference - Key implementations
    fn func_vlookup(args: &[CellValue], sheet: &Sheet) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let lookup_value = &args[0];
        let table_array_start = match &args[1] {
            CellValue::Text(s) => CellPos::from_a1(s),
            _ => None,
        };
        let col_index = args[2].as_number().unwrap_or(1.0) as usize;
        let range_lookup = args.get(3).and_then(|v| v.as_number()).unwrap_or(1.0) != 0.0;

        if let Some(start) = table_array_start {
            // Simplified - would need range parsing
            CellValue::Error(CellError::Name)
        } else {
            CellValue::Error(CellError::Ref)
        }
    }

    fn func_hlookup(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_xlookup(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_index(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_match(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_xmatch(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_lookup(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }

    fn func_choose(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        let index = args[0].as_number().unwrap_or(0.0) as usize;
        if index == 0 || index > args.len() - 1 {
            CellValue::Error(CellError::Value)
        } else {
            args[index].clone()
        }
    }

    fn func_offset(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_indirect(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_address(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_row(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_column(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_rows(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_columns(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_areas(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_transpose(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_sort(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_sortby(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_filter(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_unique(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_sequence(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_randarray(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }

    // Information
    fn func_isblank(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(args[0].is_empty())
    }

    fn func_iserror(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(matches!(args[0], CellValue::Error(_)))
    }

    fn func_iserr(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(matches!(args[0], CellValue::Error(e) if !matches!(e, CellError::NA)))
    }

    fn func_isna(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(matches!(args[0], CellValue::Error(CellError::NA)))
    }

    fn func_isnumber(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(args[0].as_number().is_some())
    }

    fn func_istext(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(matches!(args[0], CellValue::Text(_)))
    }

    fn func_islogical(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(matches!(args[0], CellValue::Boolean(_)))
    }

    fn func_isref(_args: &[CellValue]) -> CellValue { CellValue::Boolean(false) }
    fn func_isnontext(args: &[CellValue]) -> CellValue { CellValue::Boolean(!matches!(args.get(0), Some(CellValue::Text(_)))) }
    fn func_iseven(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(args[0].as_number().map(|n| n as i64 % 2 == 0).unwrap_or(false))
    }
    fn func_isodd(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        CellValue::Boolean(args[0].as_number().map(|n| n as i64 % 2 != 0).unwrap_or(false))
    }
    fn func_isformula(_args: &[CellValue]) -> CellValue { CellValue::Boolean(false) }
    fn func_type(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_cell(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_info(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_errortype(args: &[CellValue]) -> CellValue {
        if args.is_empty() { return CellValue::Error(CellError::Value); }
        if let CellValue::Error(e) = &args[0] {
            CellValue::Number(match e {
                CellError::DivZero => 1.0,
                CellError::Value => 2.0,
                CellError::Ref => 4.0,
                CellError::Name => 5.0,
                CellError::Num => 6.0,
                CellError::NA => 7.0,
            })
        } else {
            CellValue::Error(CellError::NA)
        }
    }

    // Financial - Key implementations
    fn func_pv(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let rate = args[0].as_number().unwrap_or(0.0);
        let nper = args[1].as_number().unwrap_or(0.0);
        let pmt = args[2].as_number().unwrap_or(0.0);
        let fv = args.get(3).and_then(|v| v.as_number()).unwrap_or(0.0);
        let type_ = args.get(4).and_then(|v| v.as_number()).unwrap_or(0.0);

        if rate == 0.0 {
            CellValue::Number(-(pv + fv))
        } else {
            let pv = -(pmt * (1.0 + rate * type_) * (1.0 - (1.0 + rate).powf(-nper)) / rate + fv * (1.0 + rate).powf(-nper));
            CellValue::Number(pv)
        }
    }

    fn func_fv(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let rate = args[0].as_number().unwrap_or(0.0);
        let nper = args[1].as_number().unwrap_or(0.0);
        let pmt = args[2].as_number().unwrap_or(0.0);
        let pv = args.get(3).and_then(|v| v.as_number()).unwrap_or(0.0);
        let type_ = args.get(4).and_then(|v| v.as_number()).unwrap_or(0.0);

        if rate == 0.0 {
            CellValue::Number(-(pv + pmt * nper))
        } else {
            let fv = -(pv * (1.0 + rate).powf(nper) + pmt * (1.0 + rate * type_) * ((1.0 + rate).powf(nper) - 1.0) / rate);
            CellValue::Number(fv)
        }
    }

    fn func_pmt(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let rate = args[0].as_number().unwrap_or(0.0);
        let nper = args[1].as_number().unwrap_or(0.0);
        let pv = args[2].as_number().unwrap_or(0.0);
        let fv = args.get(3).and_then(|v| v.as_number()).unwrap_or(0.0);
        let type_ = args.get(4).and_then(|v| v.as_number()).unwrap_or(0.0);

        if rate == 0.0 {
            CellValue::Number(-(pv + fv) / nper)
        } else {
            let pmt = -(rate * (pv * (1.0 + rate).powf(nper) + fv)) / ((1.0 + rate * type_) * ((1.0 + rate).powf(nper) - 1.0));
            CellValue::Number(pmt)
        }
    }

    fn func_nper(args: &[CellValue]) -> CellValue {
        if args.len() < 3 { return CellValue::Error(CellError::Value); }
        let rate = args[0].as_number().unwrap_or(0.0);
        let pmt = args[1].as_number().unwrap_or(0.0);
        let pv = args[2].as_number().unwrap_or(0.0);
        let fv = args.get(3).and_then(|v| v.as_number()).unwrap_or(0.0);
        let type_ = args.get(4).and_then(|v| v.as_number()).unwrap_or(0.0);

        if rate == 0.0 {
            CellValue::Number(-(pv + fv) / pmt)
        } else {
            let nper = (-(1.0 + rate * type_) * pmt / (rate * pv + rate * fv * (1.0 + rate).powf(-nper)) + 1.0).ln() / (1.0 + rate).ln();
            CellValue::Number(nper)
        }
    }

    fn func_rate(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_npv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_irr(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_xnpv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_xirr(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_mirr(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_ppmt(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_ipmt(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_cumprinc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_cumipmt(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_db(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_ddb(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_sln(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_syd(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_vdb(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_amordegrc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_amorlinc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_accrint(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_accrintm(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_coupdaybs(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_coupdays(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_coupdaysnc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_coupncd(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_coupnum(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_couppcd(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_disc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_duration(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_effect(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_intrate(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_mduration(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_nominal(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_oddfprice(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_oddfyield(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_oddlprice(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_oddlyield(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_price(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_pricedisc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_pricemat(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_received(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_yield(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_yielddisc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_yieldmat(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_tbilleq(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_tbillprice(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_tbillyield(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }

    // Engineering
    fn func_convert(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_complex(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imabs(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imaginary(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imargument(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imconjugate(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imcos(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imcosh(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imcot(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imcsc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imcsch(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imdiv(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imexp(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imln(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imlog10(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imlog2(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_impower(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_improduct(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imreal(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imsec(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imsech(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imsin(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imsinh(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imsqrt(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imsub(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imsum(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_imtan(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_besseli(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_besselj(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_besselk(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_bessely(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_delta(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_erf(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_erfc(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_erfc_precise(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_erf_precise(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_gestep(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_hex2bin(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_hex2dec(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_hex2oct(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_oct2bin(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_oct2dec(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_oct2hex(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_bin2dec(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_bin2hex(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_bin2oct(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_dec2bin(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_dec2hex(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_dec2oct(_args: &[CellValue]) -> CellValue { CellValue::Error(CellError::Name) }

    // Additional functions
    fn func_sumproduct(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_subtotal(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
    fn func_aggregate(_args: &[CellValue], _sheet: &Sheet) -> CellValue { CellValue::Error(CellError::Name) }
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
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        match extension.as_str() {
            #[cfg(feature = "xlsx")]
            "xlsx" => {
                let model = import_xlsx(path)?;
                Ok(model)
            }
            _ => {
                // Default: create empty model (ODS/CSV not yet implemented)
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
        }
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

    /// Create a new CalcModel with the same content for export
    pub fn clone_for_export(&self) -> Self {
        let new_model = Self::new();

        // Copy sheets
        for sheet in self.sheets() {
            let new_sheet = Arc::new(Sheet::new(sheet.name().to_string(), new_model.formula_engine.clone()));
            // Copy cells
            let cells = sheet.cells.read();
            let mut new_cells = new_sheet.cells.write();
            for (pos, cell) in cells.iter() {
                new_cells.insert(*pos, cell.clone());
            }
            // Copy column widths
            let col_widths = sheet.col_widths.read();
            *new_sheet.col_widths.write() = col_widths.clone();
            // Copy row heights
            let row_heights = sheet.row_heights.read();
            *new_sheet.row_heights.write() = row_heights.clone();
            new_model.sheets.write().push(new_sheet);
        }

        // Copy charts
        for sheet in self.sheets() {
            let charts = sheet.charts.read();
            let new_sheet = new_model.sheets.read().iter()
                .find(|s| s.name() == sheet.name())
                .unwrap();
            let mut new_charts = new_sheet.charts.write();
            for (id, chart) in charts.iter() {
                new_charts.insert(id.clone(), chart.clone());
            }
        }

        *new_model.title.write() = self.title.read().clone();
        *new_model.path.write() = self.path.read().clone();
        *new_model.modified.write() = self.modified.read().clone();

        new_model
    }
}