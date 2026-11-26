use std::fmt;

use crate::ir::ast::{Literal, Name, Type};

type Label = String;

pub type TACProgram = Vec<Instruction>;

#[derive(Debug, Clone, PartialEq)]
pub enum Address {
    Variable(Name, Type),
    Constant(Literal, Type),
    Temporary(Name, Type),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    Label(Label),
    CopyAssignment(Address, Address),
    UnaryAssignment(Operator, Address, Address),
    BinaryAssignment(Operator, Address, Address, Address),
    JMP(Label),
    ConditionalJMP(Address, Label),
    ConditionalJMPFalse(Address, Label),
    ConditionalJMPRelational(Operator, Address, Address, Label),
    Param(Address),
    Call(Option<Address>, Name, usize),   // It is either 'call p, n' or 'y = call p, n'
    Store(Address, Address, Address),     // x[i] = y
    Load(Address, Address, Address),      // x = y[i]
    Return(Option<Address>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Operator {
    Add,               // a + b
    Sub,               // a - b
    Mul,               // a * b
    Div,               // a / b
    Neg,               // -a
    LT,                // a < b
    LTE,               // a <= b
    GT,                // a > b
    GTE,               // a >= b
    EQ,                // a == b
    NE,                // a != b
    SL,                // shift left
    SR,                // shift right
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Address::Variable(name, _) | Address::Temporary(name, _) => write!(f, "{}", name),
            Address::Constant(Literal::Int(n), _) => write!(f, "{}", n),
            Address::Constant(Literal::Float(x), _) => write!(f, "{}", x),
            Address::Constant(Literal::Bool(b), _) => write!(f, "{}", b),
            Address::Constant(Literal::Str(s), _) => write!(f, "{:?}", s),
        }
    }
}

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let symbol = match self {
            Operator::Add => "+",
            Operator::Sub | Operator::Neg => "-",
            Operator::Mul => "*",
            Operator::Div => "/",
            Operator::LT => "<",
            Operator::LTE => "<=",
            Operator::GT => ">",
            Operator::GTE => ">=",
            Operator::EQ => "==",
            Operator::NE => "!=",
            Operator::SL => "<<",
            Operator::SR => ">>",
        };
        write!(f, "{}", symbol)
    }
}

/// Generated labels already end with ':' ("Label1:"); function labels don't ("main").
fn target(label: &str) -> &str {
    label.trim_end_matches(':')
}

impl fmt::Display for Instruction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Instruction::Label(l) => write!(f, "{}:", target(l)),
            Instruction::CopyAssignment(x, y) => write!(f, "{} := {}", x, y),
            Instruction::UnaryAssignment(op, x, y) => write!(f, "{} := {} {}", x, op, y),
            Instruction::BinaryAssignment(op, t, a, b) => write!(f, "{} := {} {} {}", t, a, op, b),
            Instruction::JMP(l) => write!(f, "goto {}", target(l)),
            Instruction::ConditionalJMP(a, l) => write!(f, "if {} goto {}", a, target(l)),
            Instruction::ConditionalJMPFalse(a, l) => write!(f, "if_false {} goto {}", a, target(l)),
            Instruction::ConditionalJMPRelational(op, a, b, l) => {
                write!(f, "if {} {} {} goto {}", a, op, b, target(l))
            }
            Instruction::Param(a) => write!(f, "param {}", a),
            Instruction::Call(None, name, n) => write!(f, "call {}, {}", name, n),
            Instruction::Call(Some(t), name, n) => write!(f, "{} := call {}, {}", t, name, n),
            Instruction::Store(x, i, y) => write!(f, "{}[{}] := {}", x, i, y),
            Instruction::Load(x, y, i) => write!(f, "{} := {}[{}]", x, y, i),
            Instruction::Return(None) => write!(f, "return"),
            Instruction::Return(Some(a)) => write!(f, "return {}", a),
        }
    }
}

// do i = i + 1 while(a[i] < v);
//
// L1:                                    # Label("L1")
//   t1 = i + 1           # BinaryAssignment(Add, t1, i, 1)
//   i  = t1              # CopyAssignment(i, t1)
//   t2 = i * 8           # BinaryAssignment(Mul, t2, i, 8)
//   t3 = a[t2]           # Load(t3, a, t2)
//   if t3 < v goto L1    # ConditionalJMPRelational(LT, t3, v, "L1")
//
