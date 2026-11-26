//! Integration tests for the MiniC TAC code generator.

use mini_c::ir::ast::{CheckedExpr, CheckedStmt, ExprD, Expr, Literal, Statement, StatementD, Type};
use mini_c::ir::tac::{Address, Instruction, Operator};
use mini_c::codegen::tac_code_gen::{Environment, translate_program, translate_statement};
use mini_c::parser::program;
use mini_c::semantic::type_check;
use nom::combinator::all_consuming;

// --- Helpers for whole programs: parse, type-check, translate ---

fn tac(src: &str) -> Vec<Instruction> {
    let (_, unchecked) = all_consuming(program)(src).expect("should parse");
    translate_program(type_check(&unchecked).expect("should type-check"))
}

fn tac_lines(src: &str) -> Vec<String> {
    tac(src).iter().map(|i| i.to_string()).collect()
}

fn int(n: i64) -> Address {
    Address::Constant(Literal::Int(n), Type::Int)
}

// --- Helpers to build type-annotated AST nodes ---

fn int_var(name: &str) -> CheckedExpr {
    ExprD { exp: Expr::Ident(name.to_string()), ty: Type::Int }
}

fn add(left: CheckedExpr, right: CheckedExpr) -> CheckedExpr {
    ExprD { exp: Expr::Add(Box::new(left), Box::new(right)), ty: Type::Int }
}

fn lt(left: CheckedExpr, right: CheckedExpr) -> CheckedExpr {
    ExprD { exp: Expr::Lt(Box::new(left), Box::new(right)), ty: Type::Bool }
}

fn assign(name: &str, value: CheckedExpr) -> CheckedStmt {
    StatementD {
        stmt: Statement::Assign {
            target: Box::new(ExprD { exp: Expr::Ident(name.to_string()), ty: value.ty.clone() }),
            value: Box::new(value),
        },
        ty: Type::Unit,
    }
}

// Fixture: if (x < y) { z = x + y; } else { z = x; }
//
// Expected TAC:
//   if x >= y goto Label1:    <- negated relational jumps to else
//   temp1 = x + y
//   z = temp1
//   goto Label2:
//   Label1:
//   z = x
//   Label2:
#[test]
fn test_if_else_with_relational_condition() {
    let stmt = StatementD {
        stmt: Statement::If {
            cond:        Box::new(lt(int_var("x"), int_var("y"))),
            then_branch: Box::new(assign("z", add(int_var("x"), int_var("y")))),
            else_branch: Some(Box::new(assign("z", int_var("x")))),
        },
        ty: Type::Unit,
    };

    let mut env = Environment::new();
    let instructions = translate_statement(stmt, &mut env);

    let x    = Address::Variable("x".to_string(), Type::Int);
    let y    = Address::Variable("y".to_string(), Type::Int);
    let z    = Address::Variable("z".to_string(), Type::Int);
    let temp = Address::Temporary("temp1".to_string(), Type::Int);

    assert_eq!(instructions, vec![
        Instruction::ConditionalJMPRelational(Operator::GTE, x.clone(), y.clone(), "Label1:".to_string()),
        Instruction::BinaryAssignment(Operator::Add, temp.clone(), x.clone(), y.clone()),
        Instruction::CopyAssignment(z.clone(), temp),
        Instruction::JMP("Label2:".to_string()),
        Instruction::Label("Label1:".to_string()),
        Instruction::CopyAssignment(z, x),
        Instruction::Label("Label2:".to_string()),
    ]);
}

// --- ADT constructors: allocate, store tag at offset 0, fields at 8, 16, ... ---

#[test]
fn test_construct_with_payload_allocates_and_stores_tag_and_fields() {
    let instructions = tac(
        "type Shape = Circle(int) | Rectangle(int, int);
         void main() { Shape s = Rectangle(2, 5); }",
    );

    let shape = Type::Named("Shape".to_string());
    let obj = Address::Temporary("temp1".to_string(), shape.clone());

    assert_eq!(instructions, vec![
        Instruction::Label("main".to_string()),
        Instruction::Param(int(24)),
        Instruction::Call(Some(obj.clone()), "@alloc".to_string(), 1),
        Instruction::Store(obj.clone(), int(0), int(1)),   // Rectangle is variant 1
        Instruction::Store(obj.clone(), int(8), int(2)),
        Instruction::Store(obj.clone(), int(16), int(5)),
        Instruction::CopyAssignment(Address::Variable("s".to_string(), shape), obj),
    ]);
}

#[test]
fn test_construct_without_payload_allocates_only_the_tag() {
    assert_eq!(
        tac_lines(
            "type OptionInt = Some(int) | None;
             void main() { OptionInt o = None; }",
        ),
        vec!["main:", "param 8", "temp1 := call @alloc, 1", "temp1[0] := 1", "o := temp1"],
    );
}

// --- match: one failure label per arm, tests before bindings, goto end ---

#[test]
fn test_match_tests_tag_binds_fields_and_returns_from_arm() {
    assert_eq!(
        tac_lines(
            "type Shape = Circle(int) | Rectangle(int, int);
             int area(Shape s) {
               match (s) {
                 Circle(r) => { return r; }
                 Rectangle(w, h) => { return w + h; }
               }
               return 0;
             }
             void main() { }",
        ),
        vec![
            "area:",
            "temp1 := s[0]",
            "if temp1 != 0 goto Label2",
            "r := s[8]",
            "return r",
            "goto Label1",
            "Label2:",
            "temp2 := s[0]",
            "if temp2 != 1 goto Label3",
            "w := s[8]",
            "h := s[16]",
            "temp3 := w + h",
            "return temp3",
            "goto Label1",
            "Label3:",
            "Label1:",
            "return 0",
            "main:",
        ],
    );
}

#[test]
fn test_match_nested_pattern_checks_inner_tag_with_same_failure_label() {
    assert_eq!(
        tac_lines(
            "type List = Cons(int, List) | Nil;
             int second(List l) {
               match (l) {
                 Cons(_, Cons(x, _)) => { return x; }
                 _ => { return 0; }
               }
               return 0;
             }
             void main() { }",
        ),
        vec![
            "second:",
            "temp1 := l[0]",
            "if temp1 != 0 goto Label2",
            "temp2 := l[16]",
            "temp3 := temp2[0]",
            "if temp3 != 0 goto Label2",
            "x := temp2[8]",
            "return x",
            "goto Label1",
            "Label2:",
            "return 0",          // `_` arm: no test at all
            "goto Label1",
            "Label3:",
            "Label1:",
            "return 0",
            "main:",
        ],
    );
}

#[test]
fn test_match_binding_arm_copies_whole_value_without_test() {
    assert_eq!(
        tac_lines(
            "type OptionInt = Some(int) | None;
             int get(OptionInt o, int d) {
               match (o) {
                 Some(v) => { return v; }
                 other => { return d; }
               }
               return d;
             }
             void main() { }",
        ),
        vec![
            "get:",
            "temp1 := o[0]",
            "if temp1 != 0 goto Label2",
            "v := o[8]",
            "return v",
            "goto Label1",
            "Label2:",
            "other := o",
            "return d",
            "goto Label1",
            "Label3:",
            "Label1:",
            "return d",
            "main:",
        ],
    );
}

#[test]
fn test_translate_program_emits_every_function_in_source_order() {
    let labels: Vec<String> = tac_lines(
        "int one() { return 1; }
         void main() { int x = 2; }
         int three() { return 3; }",
    )
    .into_iter()
    .filter(|line| line.ends_with(':'))
    .collect();
    assert_eq!(labels, vec!["one:", "main:", "three:"]);
}

#[test]
fn test_display_uses_slide_notation() {
    let x = Address::Variable("x".to_string(), Type::Int);
    let s = Address::Variable("s".to_string(), Type::Named("Shape".to_string()));
    let rendered: Vec<String> = vec![
        Instruction::Label("Label1:".to_string()),
        Instruction::ConditionalJMPRelational(Operator::GTE, x.clone(), int(0), "Label1:".to_string()),
        Instruction::ConditionalJMPFalse(x.clone(), "Label1:".to_string()),
        Instruction::Load(x.clone(), s.clone(), int(8)),
        Instruction::Store(s, int(0), int(1)),
        Instruction::Param(Address::Constant(Literal::Str("hi".to_string()), Type::Str)),
        Instruction::Return(None),
    ]
    .iter()
    .map(|i| i.to_string())
    .collect();
    assert_eq!(rendered, vec![
        "Label1:",
        "if x >= 0 goto Label1",
        "if_false x goto Label1",
        "x := s[8]",
        "s[0] := 1",
        "param \"hi\"",
        "return",
    ]);
}
