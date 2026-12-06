use serde::Serialize;

use super::super::lift::Expression;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Register {
    Gpr(u8),
    Fpr(u8),
    Link,
    Count,
    Zero,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) enum Value {
    Reg(Register),
    Imm(u64),
}

impl Value {
    pub(super) fn gpr(index: u8) -> Self {
        Self::Reg(Register::Gpr(index))
    }

    pub(super) fn zero() -> Self {
        Self::Imm(0)
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) enum Width {
    Word,
    Double,
    SignedWord,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) enum Binary {
    Add,
    Sub,
    Mul,
    And,
    Or,
    Xor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Update {
    None,
    Before,
    After,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct Address {
    pub base: Value,
    pub displacement: i64,
    pub update: Update,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) enum Condition {
    ArmFlags(u8),
    PowerFlag {
        bit: u8,
        set: bool,
    },
    Zero {
        value: Value,
        width: Width,
        zero: bool,
    },
    Bit {
        value: Value,
        bit: u8,
        set: bool,
    },
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) enum Target {
    Direct(u64),
    Register(Register),
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub(super) enum Op {
    Nop,
    Set {
        dst: Register,
        value: Value,
    },
    Insert {
        dst: Register,
        mask: u64,
        value: u64,
        width: Width,
    },
    ArmWord {
        dst: Register,
        expression: Expression,
    },
    Binary {
        dst: Register,
        op: Binary,
        left: Value,
        right: Value,
        width: Width,
        flags: bool,
    },
    ComparePower {
        left: Value,
        right: Value,
        width: Width,
        signed: bool,
    },
    Transfer {
        load: bool,
        reg: Register,
        pair: Option<Register>,
        size: u8,
        address: Address,
    },
    Float {
        dst: Register,
        op: Binary,
        left: Register,
        right: Register,
    },
    Branch {
        condition: Condition,
        target: u64,
    },
    Jump {
        target: Target,
        call: bool,
    },
    Return {
        reg: Register,
    },
}
