#[cfg(test)]
mod tests {
    use super::model::{FormulaParser, FormulaAST, FormulaEngine, CellPos, Sheet, BinaryOperator, UnaryOperator};
    use super::model::CellValue;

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
}