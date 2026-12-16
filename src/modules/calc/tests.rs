#[cfg(test)]
mod tests {
    use super::model::{FormulaParser, FormulaAST, FormulaEngine, CellPos, Sheet, BinaryOperator, UnaryOperator, CellError};
    use super::model::CellValue;
    use super::chart::{Chart, ChartType, ChartStyle, ChartData, ChartSeries, CellRange, ChartRenderer, ChartPosition, ChartSize};

    #[test]
    fn test_parse_number() {
        let ast = FormulaParser::parse("42").unwrap();
        assert_eq!(ast, FormulaAST::Number(42.0));

        let ast = FormulaParser::parse("3.14").unwrap();
        assert_eq!(ast, FormulaAST::Number(3.14));

        let ast = FormulaParser::parse(".5").unwrap();
        assert_eq!(ast, FormulaAST::Number(0.5));
    }

    #[test]
    fn test_parse_string() {
        let ast = FormulaParser::parse(r#""hello""#).unwrap();
        assert_eq!(ast, FormulaAST::String("hello".to_string()));

        let ast = FormulaParser::parse(r#""hello ""world"""#).unwrap();
        assert_eq!(ast, FormulaAST::String(r#"hello "world""#.to_string()));
    }

    #[test]
    fn test_parse_cell_ref() {
        let ast = FormulaParser::parse("A1").unwrap();
        assert_eq!(ast, FormulaAST::CellRef(CellPos::new(0, 0)));

        let ast = FormulaParser::parse("Z100").unwrap();
        assert_eq!(ast, FormulaAST::CellRef(CellPos::new(25, 99)));

        let ast = FormulaParser::parse("AA1").unwrap();
        assert_eq!(ast, FormulaAST::CellRef(CellPos::new(26, 0)));
    }

    #[test]
    fn test_parse_range() {
        let ast = FormulaParser::parse("A1:B2").unwrap();
        assert_eq!(ast, FormulaAST::RangeRef(CellPos::new(0, 0), CellPos::new(1, 1)));
    }

    #[test]
    fn test_parse_arithmetic() {
        let ast = FormulaParser::parse("1+2").unwrap();
        assert_eq!(ast, FormulaAST::BinaryOp {
            left: Box::new(FormulaAST::Number(1.0)),
            op: BinaryOperator::Add,
            right: Box::new(FormulaAST::Number(2.0)),
        });

        let ast = FormulaParser::parse("2*3+4").unwrap();
        // Should be (2*3)+4 due to precedence
        assert_eq!(ast, FormulaAST::BinaryOp {
            left: Box::new(FormulaAST::BinaryOp {
                left: Box::new(FormulaAST::Number(2.0)),
                op: BinaryOperator::Multiply,
                right: Box::new(FormulaAST::Number(3.0)),
            }),
            op: BinaryOperator::Add,
            right: Box::new(FormulaAST::Number(4.0)),
        });
    }

    #[test]
    fn test_parse_parentheses() {
        let ast = FormulaParser::parse("(1+2)*3").unwrap();
        assert_eq!(ast, FormulaAST::BinaryOp {
            left: Box::new(FormulaAST::BinaryOp {
                left: Box::new(FormulaAST::Number(1.0)),
                op: BinaryOperator::Add,
                right: Box::new(FormulaAST::Number(2.0)),
            }),
            op: BinaryOperator::Multiply,
            right: Box::new(FormulaAST::Number(3.0)),
        });
    }

    #[test]
    fn test_parse_functions() {
        let ast = FormulaParser::parse("SUM(A1:A10)").unwrap();
        assert_eq!(ast, FormulaAST::Function {
            name: "SUM".to_string(),
            args: vec![FormulaAST::RangeRef(CellPos::new(0, 0), CellPos::new(0, 9))],
        });

        let ast = FormulaParser::parse("IF(A1>0, B1, C1)").unwrap();
        assert_eq!(ast, FormulaAST::Function {
            name: "IF".to_string(),
            args: vec![
                FormulaAST::BinaryOp {
                    left: Box::new(FormulaAST::CellRef(CellPos::new(0, 0))),
                    op: BinaryOperator::GreaterThan,
                    right: Box::new(FormulaAST::Number(0.0)),
                },
                FormulaAST::CellRef(CellPos::new(1, 0)),
                FormulaAST::CellRef(CellPos::new(2, 0)),
            ],
        });
    }

    #[test]
    fn test_parse_unary() {
        let ast = FormulaParser::parse("-5").unwrap();
        assert_eq!(ast, FormulaAST::UnaryOp {
            op: UnaryOperator::Minus,
            expr: Box::new(FormulaAST::Number(5.0)),
        });

        let ast = FormulaParser::parse("+5").unwrap();
        assert_eq!(ast, FormulaAST::Number(5.0)); // Unary plus is no-op

        let ast = FormulaParser::parse("5%").unwrap();
        assert_eq!(ast, FormulaAST::UnaryOp {
            op: UnaryOperator::Percent,
            expr: Box::new(FormulaAST::Number(5.0)),
        });
    }

    #[test]
    fn test_parse_comparison() {
        let ast = FormulaParser::parse("A1=B1").unwrap();
        assert_eq!(ast, FormulaAST::BinaryOp {
            left: Box::new(FormulaAST::CellRef(CellPos::new(0, 0))),
            op: BinaryOperator::Equal,
            right: Box::new(FormulaAST::CellRef(CellPos::new(1, 0))),
        });

        let ast = FormulaParser::parse("A1<>B1").unwrap();
        assert_eq!(ast, FormulaAST::BinaryOp {
            left: Box::new(FormulaAST::CellRef(CellPos::new(0, 0))),
            op: BinaryOperator::NotEqual,
            right: Box::new(FormulaAST::CellRef(CellPos::new(1, 0))),
        });
    }

    #[test]
    fn test_parse_concat() {
        let ast = FormulaParser::parse("A1 & B1").unwrap();
        assert_eq!(ast, FormulaAST::BinaryOp {
            left: Box::new(FormulaAST::CellRef(CellPos::new(0, 0))),
            op: BinaryOperator::Concat,
            right: Box::new(FormulaAST::CellRef(CellPos::new(1, 0))),
        });
    }

    #[test]
    fn test_formula_engine_evaluation() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        // Set some values
        sheet.set_value(CellPos::new(0, 0), CellValue::Number(10.0));
        sheet.set_value(CellPos::new(1, 0), CellValue::Number(20.0));

        // Test SUM
        let ast = FormulaParser::parse("A1+B1").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(30.0));

        // Test multiplication
        let ast = FormulaParser::parse("A1*2").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(20.0));
    }

    #[test]
    fn test_formula_engine_functions() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        sheet.set_value(CellPos::new(0, 0), CellValue::Number(10.0));
        sheet.set_value(CellPos::new(1, 0), CellValue::Number(20.0));
        sheet.set_value(CellPos::new(2, 0), CellValue::Number(30.0));

        // SUM
        let ast = FormulaParser::parse("SUM(A1:C1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(60.0));

        // AVERAGE
        let ast = FormulaParser::parse("AVERAGE(A1:C1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(20.0));

        // MAX
        let ast = FormulaParser::parse("MAX(A1:C1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(30.0));

        // MIN
        let ast = FormulaParser::parse("MIN(A1:C1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(10.0));

        // COUNT
        let ast = FormulaParser::parse("COUNT(A1:C1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(3.0));

        // IF
        let ast = FormulaParser::parse("IF(A1>15, \"yes\", \"no\")").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("no".to_string()));

        sheet.set_value(CellPos::new(0, 0), CellValue::Number(20.0));
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("yes".to_string()));
    }

    #[test]
    fn test_dependency_tracking() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        // Set A1=10, B1=20
        sheet.set_value(CellPos::new(0, 0), CellValue::Number(10.0));
        sheet.set_value(CellPos::new(1, 0), CellValue::Number(20.0));

        // Set C1 = A1+B1
        let ast = FormulaParser::parse("A1+B1").unwrap();
        let deps = CalcModel::extract_dependencies(&ast);
        assert_eq!(deps, vec![CellPos::new(0, 0), CellPos::new(1, 0)]);

        sheet.set_formula(CellPos::new(2, 0), "A1+B1".to_string(), deps);
        engine.set_formula_ast(CellPos::new(2, 0), ast);

        // Evaluate C1
        let result = engine.evaluate(&sheet, &sheet.get_cell(CellPos::new(2, 0)).value);
        assert_eq!(result, CellValue::Number(30.0));

        // Change A1 to 100
        sheet.set_value(CellPos::new(0, 0), CellValue::Number(100.0));

        // Recalculate
        engine.recalculate_from(&sheet, CellPos::new(0, 0));

        // C1 should now be 120
        let c1 = sheet.get_cell(CellPos::new(2, 0));
        assert_eq!(c1.computed_value, Some(CellValue::Number(120.0)));
    }

    #[test]
    fn test_cell_pos_a1() {
        assert_eq!(CellPos::from_a1("A1"), Some(CellPos::new(0, 0)));
        assert_eq!(CellPos::from_a1("Z1"), Some(CellPos::new(25, 0)));
        assert_eq!(CellPos::from_a1("AA1"), Some(CellPos::new(26, 0)));
        assert_eq!(CellPos::from_a1("IV65536"), Some(CellPos::new(255, 65535)));
        assert_eq!(CellPos::from_a1("XFD1048576"), Some(CellPos::new(16383, 1048575)));

        assert_eq!(CellPos::new(0, 0).to_a1(), "A1");
        assert_eq!(CellPos::new(25, 0).to_a1(), "Z1");
        assert_eq!(CellPos::new(26, 0).to_a1(), "AA1");
        assert_eq!(CellPos::new(16383, 1048575).to_a1(), "XFD1048576");
    }

    #[test]
    fn test_math_functions() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        sheet.set_value(CellPos::new(0, 0), CellValue::Number(10.0));
        sheet.set_value(CellPos::new(1, 0), CellValue::Number(20.0));
        sheet.set_value(CellPos::new(2, 0), CellValue::Number(-5.0));

        // ABS
        let ast = FormulaParser::parse("ABS(C1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(5.0));

        // ROUND
        sheet.set_value(CellPos::new(0, 0), CellValue::Number(3.14159));
        let ast = FormulaParser::parse("ROUND(A1, 2)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(3.14));

        // ROUNDUP
        let ast = FormulaParser::parse("ROUNDUP(3.14159, 2)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(3.15));

        // ROUNDDOWN
        let ast = FormulaParser::parse("ROUNDDOWN(3.14159, 2)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(3.14));

        // INT
        let ast = FormulaParser::parse("INT(3.7)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(3.0));

        // POWER
        let ast = FormulaParser::parse("POWER(2, 3)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(8.0));

        // SQRT
        let ast = FormulaParser::parse("SQRT(16)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(4.0));

        // MOD
        let ast = FormulaParser::parse("MOD(10, 3)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(1.0));

        // SIGN
        let ast = FormulaParser::parse("SIGN(-5)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(-1.0));

        // PRODUCT
        let ast = FormulaParser::parse("PRODUCT(A1:B1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(200.0));

        // SUMSQ
        let ast = FormulaParser::parse("SUMSQ(3, 4)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(25.0));
    }

    #[test]
    fn test_logical_functions() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        sheet.set_value(CellPos::new(0, 0), CellValue::Number(10.0));
        sheet.set_value(CellPos::new(1, 0), CellValue::Number(20.0));

        // IF
        let ast = FormulaParser::parse("IF(A1>15, \"yes\", \"no\")").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("no".to_string()));

        sheet.set_value(CellPos::new(0, 0), CellValue::Number(20.0));
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("yes".to_string()));

        // AND
        let ast = FormulaParser::parse("AND(A1>5, B1>15)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        // OR
        let ast = FormulaParser::parse("OR(A1>25, B1>15)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        // NOT
        let ast = FormulaParser::parse("NOT(A1>5)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(false));

        // IFERROR
        sheet.set_value(CellPos::new(0, 0), CellValue::Error(CellError::DivZero));
        let ast = FormulaParser::parse("IFERROR(A1, \"error\")").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("error".to_string()));

        // IFNA
        sheet.set_value(CellPos::new(0, 0), CellValue::Error(CellError::NA));
        let ast = FormulaParser::parse("IFNA(A1, \"na\")").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("na".to_string()));
    }

    #[test]
    fn test_text_functions() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        sheet.set_value(CellPos::new(0, 0), CellValue::Text("Hello".to_string()));
        sheet.set_value(CellPos::new(1, 0), CellValue::Text("World".to_string()));
        sheet.set_value(CellPos::new(2, 0), CellValue::Text("  Test  ".to_string()));

        // CONCAT
        let ast = FormulaParser::parse("CONCAT(A1, \" \", B1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("Hello World".to_string()));

        // LEFT
        let ast = FormulaParser::parse("LEFT(A1, 3)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("Hel".to_string()));

        // RIGHT
        let ast = FormulaParser::parse("RIGHT(A1, 2)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("lo".to_string()));

        // MID
        let ast = FormulaParser::parse("MID(A1, 2, 3)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("ell".to_string()));

        // LEN
        let ast = FormulaParser::parse("LEN(A1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(5.0));

        // TRIM
        let ast = FormulaParser::parse("TRIM(C1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("Test".to_string()));

        // UPPER
        let ast = FormulaParser::parse("UPPER(A1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("HELLO".to_string()));

        // LOWER
        let ast = FormulaParser::parse("LOWER(A1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("hello".to_string()));

        // PROPER
        let ast = FormulaParser::parse("PROPER(\"hello world\")").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("Hello World".to_string()));

        // EXACT
        let ast = FormulaParser::parse("EXACT(A1, \"Hello\")").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        let ast = FormulaParser::parse("EXACT(A1, \"hello\")").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(false));

        // REPT
        let ast = FormulaParser::parse("REPT(\"A\", 3)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("AAA".to_string()));
    }

    #[test]
    fn test_date_functions() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        // DATE
        let ast = FormulaParser::parse("DATE(2024, 12, 25)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert!(matches!(result, CellValue::Number(_)));

        // YEAR, MONTH, DAY from serial date
        let serial = 45678.0; // Some serial date
        sheet.set_value(CellPos::new(0, 0), CellValue::Number(serial));

        let ast = FormulaParser::parse("YEAR(A1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert!(matches!(result, CellValue::Number(_)));

        let ast = FormulaParser::parse("MONTH(A1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert!(matches!(result, CellValue::Number(_)));

        let ast = FormulaParser::parse("DAY(A1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert!(matches!(result, CellValue::Number(_)));
    }

    #[test]
    fn test_financial_functions() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        // PV - Present Value
        let ast = FormulaParser::parse("PV(0.05, 10, -100, 0, 0)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert!(matches!(result, CellValue::Number(_)));

        // FV - Future Value
        let ast = FormulaParser::parse("FV(0.05, 10, -100, 0, 0)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert!(matches!(result, CellValue::Number(_)));

        // PMT - Payment
        let ast = FormulaParser::parse("PMT(0.05, 10, 1000, 0, 0)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert!(matches!(result, CellValue::Number(_)));

        // NPER - Number of periods
        let ast = FormulaParser::parse("NPER(0.05, -100, 1000, 0, 0)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert!(matches!(result, CellValue::Number(_)));
    }

    #[test]
    fn test_information_functions() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        sheet.set_value(CellPos::new(0, 0), CellValue::Number(42.0));
        sheet.set_value(CellPos::new(1, 0), CellValue::Text("test".to_string()));
        sheet.set_value(CellPos::new(2, 0), CellValue::Boolean(true));
        sheet.set_value(CellPos::new(3, 0), CellValue::Error(CellError::DivZero));
        sheet.set_value(CellPos::new(4, 0), CellValue::Error(CellError::NA));
        // Cell 5,0 is empty

        // ISBLANK
        let ast = FormulaParser::parse("ISBLANK(E1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        // ISNUMBER
        let ast = FormulaParser::parse("ISNUMBER(A1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        // ISTEXT
        let ast = FormulaParser::parse("ISTEXT(B1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        // ISLOGICAL
        let ast = FormulaParser::parse("ISLOGICAL(C1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        // ISERROR
        let ast = FormulaParser::parse("ISERROR(D1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        // ISERR (not NA)
        let ast = FormulaParser::parse("ISERR(D1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        let ast = FormulaParser::parse("ISERR(E1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(false));

        // ISNA
        let ast = FormulaParser::parse("ISNA(E1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        let ast = FormulaParser::parse("ISNA(D1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(false));

        // ISEVEN / ISODD
        let ast = FormulaParser::parse("ISEVEN(4)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        let ast = FormulaParser::parse("ISODD(3)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Boolean(true));

        // ERROR.TYPE
        let ast = FormulaParser::parse("ERROR.TYPE(D1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(1.0)); // DivZero = 1

        let ast = FormulaParser::parse("ERROR.TYPE(E1)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(7.0)); // NA = 7
    }

    #[test]
    fn test_choose_function() {
        let engine = FormulaEngine::new();
        let sheet = Sheet::new("Test".to_string(), std::sync::Arc::new(engine.clone()));

        // CHOOSE
        let ast = FormulaParser::parse("CHOOSE(2, \"A\", \"B\", \"C\")").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Text("B".to_string()));

        let ast = FormulaParser::parse("CHOOSE(1, 10, 20, 30)").unwrap();
        let result = engine.evaluate(&sheet, &ast);
        assert_eq!(result, CellValue::Number(10.0));
    }

    #[test]
    fn test_chart_types() {
        assert_eq!(ChartType::Bar as u8, 0);
        assert_eq!(ChartType::Line as u8, 4);
        assert_eq!(ChartType::Pie as u8, 6);
        assert_eq!(ChartType::Scatter as u8, 9);
    }

    #[test]
    fn test_chart_style_default() {
        let style = ChartStyle::default();
        assert_eq!(style.series_colors.len(), 8);
        assert!(style.show_grid);
        assert!(style.show_legend);
        assert!(!style.show_data_labels);
        assert_eq!(style.legend_position, LegendPosition::Right);
    }

    #[test]
    fn test_cell_range() {
        let start = CellPos::new(0, 0);
        let end = CellPos::new(2, 5);
        let range = CellRange::new(start, end);
        assert_eq!(range.rows(), 6);
        assert_eq!(range.cols(), 3);
        assert!(range.contains(CellPos::new(1, 2)));
        assert!(!range.contains(CellPos::new(3, 0)));
    }

    #[test]
    fn test_chart_data_from_ranges() {
        let data = ChartData::from_ranges(
            Some("A1:A5"),
            vec![("Series 1", "B1:B5"), ("Series 2", "C1:C5")]
        ).unwrap();

        assert!(data.categories_range.is_some());
        assert_eq!(data.series.len(), 2);
        assert_eq!(data.series[0].name, "Series 1");
        assert_eq!(data.series[1].name, "Series 2");
        assert_eq!(data.series[0].color_index, Some(0));
        assert_eq!(data.series[1].color_index, Some(1));
    }

    #[test]
    fn test_chart_creation() {
        let chart = Chart {
            id: "test_chart".to_string(),
            chart_type: ChartType::Bar,
            data: ChartData {
                categories_range: Some(CellRange::new(CellPos::new(0, 0), CellPos::new(0, 4))),
                series: vec![
                    ChartSeries {
                        name: "Sales".to_string(),
                        values_range: CellRange::new(CellPos::new(1, 0), CellPos::new(1, 4)),
                        color_index: Some(0),
                    }
                ],
                title: "Monthly Sales".to_string(),
                x_axis_title: "Month".to_string(),
                y_axis_title: "Revenue".to_string(),
            },
            style: ChartStyle::default(),
            position: ChartPosition { x: 100.0, y: 100.0 },
            size: ChartSize { width: 600.0, height: 400.0 },
        };

        assert_eq!(chart.id, "test_chart");
        assert_eq!(chart.chart_type, ChartType::Bar);
        assert_eq!(chart.data.title, "Monthly Sales");
    }
}