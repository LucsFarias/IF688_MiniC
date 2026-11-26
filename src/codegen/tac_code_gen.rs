use std::collections::HashMap;

use crate::ir::ast::{AdtDecl, CheckedProgram, CheckedFunDecl, CheckedStmt, Statement, Expr, CheckedExpr, Literal, Pattern, Type};
use crate::ir::tac::{TACProgram, Instruction, Address, Operator};

/// ADT values live in memory as 8-byte words: the variant tag at offset 0,
/// field `i` at offset `WORD * (i + 1)`.
const WORD: i64 = 8;

/// Runtime routine that allocates an ADT object. `@` cannot start a MiniC
/// identifier, so it never clashes with a user function.
const ALLOC: &str = "@alloc";

#[derive(Clone)]
pub struct Environment {
    current_label : usize,
    current_temporary: usize,
    /// Variant name -> (tag, field types). Variant names are unique program-wide.
    variants: HashMap<String, (i64, Vec<Type>)>,
}

impl Environment {
    pub fn new() -> Self {
        Self::with_types(&[])
    }

    pub fn with_types(types: &[AdtDecl]) -> Self {
        let variants = types
            .iter()
            .flat_map(|adt| adt.variants.iter().enumerate())
            .map(|(tag, variant)| (variant.name.clone(), (tag as i64, variant.fields.clone())))
            .collect();
        Self {
            current_label: 0,
            current_temporary: 0,
            variants,
        }
    }

    fn new_label(&mut self) -> String {
        self.current_label += 1;
        format!("Label{}:", self.current_label)
    }

    fn new_temporary(&mut self) -> String {
        self.current_temporary += 1;
        format!("temp{}", self.current_temporary)
    }

    fn variant(&self, name: &str) -> (i64, Vec<Type>) {
        self.variants
            .get(name)
            .cloned()
            .unwrap_or_else(|| unreachable!("[Impossible] type checker accepted unknown variant {}", name))
    }
}

fn int_constant(value: i64) -> Address {
    Address::Constant(Literal::Int(value), Type::Int)
}

fn field_offset(index: usize) -> Address {
    int_constant(WORD * (index as i64 + 1))
}

pub fn translate_program(program: CheckedProgram) -> TACProgram {
    let mut env = Environment::with_types(&program.types);
    program
        .functions
        .into_iter()
        .flat_map(|f| translate_function(f, &mut env))
        .collect()
}

fn translate_function(function: CheckedFunDecl, env: &mut Environment) -> TACProgram {
    let mut instructions =
        if let Statement::Block { seq : stmts } = function.body.stmt {
            stmts.into_iter().flat_map(|stmt| translate_statement(stmt, env)).collect::<Vec<_>>()
        } else {
            translate_statement(*(function.body), env)
        };
    instructions.insert(0, Instruction::Label(function.name.clone()));
    instructions
}

pub fn translate_statement(statement: CheckedStmt, env: &mut Environment) -> Vec<Instruction> {
    let mut res: Vec<Instruction> = Vec::new();

    match statement.stmt {
        Statement::Block{seq} => {
            seq.into_iter().flat_map(|s| translate_statement(s, env)).collect::<Vec<_>>()
        },
        Statement::Decl { name, ty, init } => {
            let (init_address, mut instructions) = translate_expression(*init, env);
            instructions.push(Instruction::CopyAssignment(Address::Variable(name, ty), init_address));
            instructions
        },
        Statement::Assign { target, value } => {
            if let Expr::Ident(name) = &target.exp {
                let var_type = target.ty.clone();
                let var_address = Address::Variable(name.to_string(), var_type);
                let (expression_address, instructions) = translate_expression(*value, env);
                res.extend(instructions);
                res.push(Instruction::CopyAssignment(var_address, expression_address));
                res
            }
            else {
                todo!()
            }
        },
        Statement::Call{name, args} => {
            // addresses_and_instructions :: [(Address, [Instruction])]
            let addresses_and_instructions = args.into_iter().map(|expr| translate_expression(expr, env)).collect::<Vec<_>>();
            let mut instructions = addresses_and_instructions.iter().fold(vec![], |mut acc, (_, inst)| {acc.extend(inst.clone()); acc});

            // includes a 'param' instruction to the
            // every addresses built from the arguments.
            for (addr, _) in &addresses_and_instructions {
                instructions.push(Instruction::Param(addr.clone()));
            }
            instructions.push(Instruction::Call(None, name, addresses_and_instructions.len()));
            instructions
        }
        Statement::If{cond, then_branch: then_body, else_branch: Some(else_body)} => {
            let label_else = env.new_label();
            let label_end_if = env.new_label();
            let mut instructions = translate_conditional(*cond, env, label_else.clone());
            instructions.extend(translate_statement(*then_body, env));
            instructions.push(Instruction::JMP(label_end_if.clone()));
            instructions.push(Instruction::Label(label_else));
            instructions.extend(translate_statement(*else_body, env));
            instructions.push(Instruction::Label(label_end_if));
            instructions
        },
        Statement::Return(None) => vec![Instruction::Return(None)],
        Statement::Return(Some(value)) => {
            let (address, mut instructions) = translate_expression(*value, env);
            instructions.push(Instruction::Return(Some(address)));
            instructions
        },
        Statement::Match { scrutinee, arms } => {
            let scrutinee_type = scrutinee.ty.clone();
            let (subject, mut instructions) = translate_expression(*scrutinee, env);
            let label_end = env.new_label();
            for arm in arms {
                let label_next = env.new_label();
                let mut bindings = vec![];
                translate_pattern(&arm.pattern, subject.clone(), scrutinee_type.clone(), &label_next, env, &mut instructions, &mut bindings);
                instructions.extend(bindings);
                instructions.extend(translate_statement(*arm.body, env));
                instructions.push(Instruction::JMP(label_end.clone()));
                instructions.push(Instruction::Label(label_next));
            }
            instructions.push(Instruction::Label(label_end));
            instructions
        },
        _ => todo!()
    }
}

/// Emits the tests of `pattern` against `subject` into `tests` (jumping to
/// `fail` on mismatch) and the binding copies into `bindings`, so an arm that
/// fails never writes to a variable.
fn translate_pattern(
    pattern: &Pattern,
    subject: Address,
    ty: Type,
    fail: &str,
    env: &mut Environment,
    tests: &mut Vec<Instruction>,
    bindings: &mut Vec<Instruction>,
) {
    match pattern {
        Pattern::Wildcard => {}
        Pattern::Bind(name) => {
            bindings.push(Instruction::CopyAssignment(Address::Variable(name.clone(), ty), subject));
        }
        Pattern::Variant { name, fields } => {
            let (tag, field_types) = env.variant(name);
            let found_tag = Address::Temporary(env.new_temporary(), Type::Int);
            tests.push(Instruction::Load(found_tag.clone(), subject.clone(), int_constant(0)));
            tests.push(Instruction::ConditionalJMPRelational(Operator::NE, found_tag, int_constant(tag), fail.to_string()));
            for (index, (field, field_type)) in fields.iter().zip(field_types).enumerate() {
                match field {
                    Pattern::Wildcard => {}
                    Pattern::Bind(var) => bindings.push(Instruction::Load(
                        Address::Variable(var.clone(), field_type),
                        subject.clone(),
                        field_offset(index),
                    )),
                    Pattern::Variant { .. } => {
                        let inner = Address::Temporary(env.new_temporary(), field_type.clone());
                        tests.push(Instruction::Load(inner.clone(), subject.clone(), field_offset(index)));
                        translate_pattern(field, inner, field_type, fail, env, tests, bindings);
                    }
                }
            }
        }
    }
}

fn translate_expression(expression: CheckedExpr, env: &mut Environment) -> (Address, Vec<Instruction>) {
    match expression.exp {
        Expr::Literal(value) => {
            (Address::Constant(value, expression.ty), vec![])
        },
        Expr::Ident(name) => {
          (Address::Variable(name.to_string(), expression.ty), vec![])
        },
        // Boolean Expressions. 'and' and 'or' implement a short circuit semantics.
        Expr::Not(exp) => {
            let (addr, mut instructions) = translate_expression(*exp, env);
            let label_false = env.new_label();
            let label_exit = env.new_label();
            let temp = Address::Temporary(env.new_temporary(), Type::Bool);
            instructions.push(Instruction::ConditionalJMPFalse(addr, label_false.clone()));
            instructions.push(Instruction::CopyAssignment(temp.clone(), Address::Constant(Literal::Bool(false), Type::Bool)));
            instructions.push(Instruction::JMP(label_exit.clone()));
            instructions.push(Instruction::Label(label_false));
            instructions.push(Instruction::CopyAssignment(temp.clone(), Address::Constant(Literal::Bool(true), Type::Bool)));
            instructions.push(Instruction::Label(label_exit));
            (temp, instructions)
        }
        Expr::Or(left, right) => {
            let (l_addr, l_instructions) = translate_expression(*left, env);
            let (r_addr, r_instructions) = translate_expression(*right, env);
            let label_true = env.new_label();
            let label_false = env.new_label();
            let label_exit = env.new_label();
            let temp = Address::Temporary(env.new_temporary(), Type::Bool);
            let mut instructions = l_instructions;
            instructions.push(Instruction::ConditionalJMPFalse(l_addr, label_false.clone()));
            instructions.push(Instruction::JMP(label_true.clone()));
            instructions.push(Instruction::Label(label_false));
            instructions.extend(r_instructions);
            instructions.push(Instruction::ConditionalJMP(r_addr, label_true.clone()));
            instructions.push(Instruction::CopyAssignment(temp.clone(), Address::Constant(Literal::Bool(false), Type::Bool)));
            instructions.push(Instruction::JMP(label_exit.clone()));
            instructions.push(Instruction::Label(label_true));
            instructions.push(Instruction::CopyAssignment(temp.clone(), Address::Constant(Literal::Bool(true), Type::Bool)));
            instructions.push(Instruction::Label(label_exit));
            (temp, instructions)
        },
        Expr::And(left, right) => {
            let (l_addr, l_instructions) = translate_expression(*left, env);
            let (r_addr, r_instructions) = translate_expression(*right, env);
            let label_false = env.new_label();
            let label_exit = env.new_label();
            let temp = Address::Temporary(env.new_temporary(), Type::Bool);
            let mut instructions = l_instructions;
            instructions.push(Instruction::ConditionalJMPFalse(l_addr, label_false.clone()));
            instructions.extend(r_instructions);
            instructions.push(Instruction::ConditionalJMPFalse(r_addr, label_false.clone()));
            instructions.push(Instruction::CopyAssignment(temp.clone(), Address::Constant(Literal::Bool(true), Type::Bool)));
            instructions.push(Instruction::JMP(label_exit.clone()));
            instructions.push(Instruction::Label(label_false));
            instructions.push(Instruction::CopyAssignment(temp.clone(), Address::Constant(Literal::Bool(false), Type::Bool)));
            instructions.push(Instruction::Label(label_exit));
            (temp, instructions)
        },
        // Arithmetic Expressions
        Expr::Add(left, right) => {
            let (l_addr, l_instructions) = translate_expression(*left, env);
            let (r_addr, r_instructions) = translate_expression(*right, env);
            let mut instructions = [l_instructions, r_instructions].concat();
            let temp = Address::Temporary(env.new_temporary(), expression.ty);
            instructions.push(Instruction::BinaryAssignment(Operator::Add, temp.clone(), l_addr, r_addr));
            (temp, instructions)
        }
        // ADT constructor: allocate the object, then store the tag and each field.
        // ponytail: payload-less variants are boxed too (one word for the tag), so
        // `match` always reads the tag at offset 0; an immediate tag would save the allocation.
        Expr::Construct { name, args } => {
            let (tag, _) = env.variant(&name);
            let mut instructions = vec![];
            let fields = args
                .into_iter()
                .map(|arg| {
                    let (address, arg_instructions) = translate_expression(arg, env);
                    instructions.extend(arg_instructions);
                    address
                })
                .collect::<Vec<_>>();
            let object = Address::Temporary(env.new_temporary(), expression.ty);
            instructions.push(Instruction::Param(int_constant(WORD * (fields.len() as i64 + 1))));
            instructions.push(Instruction::Call(Some(object.clone()), ALLOC.to_string(), 1));
            instructions.push(Instruction::Store(object.clone(), int_constant(0), int_constant(tag)));
            for (index, field) in fields.into_iter().enumerate() {
                instructions.push(Instruction::Store(object.clone(), field_offset(index), field));
            }
            (object, instructions)
        }
        _ => todo!()
    }
}

/// trCond(e, Lf): jumps to `false_label` when `e` is false; falls through when it is true.
fn translate_conditional(expression: CheckedExpr, env: &mut Environment, false_label: String) -> Vec<Instruction> {
    match expression.exp {
        Expr::Literal(Literal::Bool(true))  => vec![],
        Expr::Literal(Literal::Bool(false)) => vec![Instruction::JMP(false_label)],
        Expr::Ident(name) => {
            let addr = Address::Variable(name.to_string(), expression.ty);
            vec![Instruction::ConditionalJMPFalse(addr, false_label)]
        },
        Expr::And(left, right) => {
            let mut instructions = translate_conditional(*left, env, false_label.clone());
            instructions.extend(translate_conditional(*right, env, false_label));
            instructions
        },
        // Uses only trCond on both sides, so `a < b || c` works without
        // materialising the relational as a value.
        Expr::Or(left, right) => {
            let label_right = env.new_label();
            let label_true = env.new_label();
            let mut instructions = translate_conditional(*left, env, label_right.clone());
            instructions.push(Instruction::JMP(label_true.clone()));
            instructions.push(Instruction::Label(label_right));
            instructions.extend(translate_conditional(*right, env, false_label));
            instructions.push(Instruction::Label(label_true));
            instructions
        },
        Expr::Not(inner) => match split_relational(*inner) {
            Ok((left, right, op)) => translate_relational(left, right, op, false_label, env),
            Err(inner) => {
                let (addr, mut instructions) = translate_expression(inner, env);
                instructions.push(Instruction::ConditionalJMP(addr, false_label));
                instructions
            }
        },
        exp => match split_relational(CheckedExpr { exp, ty: expression.ty }) {
            Ok((left, right, op)) => translate_relational(left, right, negate(op), false_label, env),
            Err(other) => {
                let (addr, mut instructions) = translate_expression(other, env);
                instructions.push(Instruction::ConditionalJMPFalse(addr, false_label));
                instructions
            }
        }
    }
}

/// Splits a relational expression into its operands and the operator that holds when it is true.
fn split_relational(expression: CheckedExpr) -> Result<(CheckedExpr, CheckedExpr, Operator), CheckedExpr> {
    match expression.exp {
        Expr::Lt(left, right) => Ok((*left, *right, Operator::LT)),
        Expr::Le(left, right) => Ok((*left, *right, Operator::LTE)),
        Expr::Gt(left, right) => Ok((*left, *right, Operator::GT)),
        Expr::Ge(left, right) => Ok((*left, *right, Operator::GTE)),
        Expr::Eq(left, right) => Ok((*left, *right, Operator::EQ)),
        Expr::Ne(left, right) => Ok((*left, *right, Operator::NE)),
        exp => Err(CheckedExpr { exp, ty: expression.ty }),
    }
}

fn negate(op: Operator) -> Operator {
    match op {
        Operator::LT  => Operator::GTE,
        Operator::LTE => Operator::GT,
        Operator::GT  => Operator::LTE,
        Operator::GTE => Operator::LT,
        Operator::EQ  => Operator::NE,
        Operator::NE  => Operator::EQ,
        other => unreachable!("[Impossible] {:?} is not relational", other),
    }
}

/// Emits `if a1 op a2 goto label`: jumps when the relation `op` holds.
fn translate_relational(left: CheckedExpr, right: CheckedExpr, op: Operator, label: String, env: &mut Environment) -> Vec<Instruction> {
    let (l_addr, l_instructions) = translate_expression(left, env);
    let (r_addr, r_instructions) = translate_expression(right, env);
    let mut instructions = l_instructions;
    instructions.extend(r_instructions);
    instructions.push(Instruction::ConditionalJMPRelational(op, l_addr, r_addr, label));
    instructions
}
