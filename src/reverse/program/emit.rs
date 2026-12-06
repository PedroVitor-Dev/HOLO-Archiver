use std::fmt::Write;

use super::ir::{Binary, Condition, Op, Register, Target, Update, Value, Width};
use super::{Program, ROOT_RETURN, STACK_BASE, STACK_LEN};
use crate::reverse::lift::Isa;

const RUNTIME: &str = include_str!("runtime.c");

pub(super) fn source(program: &Program) -> String {
    let mut output = format!(
        "/* HOLO program. {} at {:#x}. {} lifted instructions. */\n\
         #define HOLO_BIG_ENDIAN {}\n\
         #define HOLO_STACK_BASE {}\n\
         #define HOLO_STACK_BYTES {STACK_LEN}u\n",
        program.architecture.name(),
        program.entry,
        program.instructions.len(),
        u8::from(program.architecture == Isa::PowerPc),
        constant(STACK_BASE),
    );
    output.push_str(RUNTIME);
    emit_image(&mut output, program);
    output.push_str("\nstatic int holo_indirect_target(uint64_t pc)\n{\n    switch (pc) {\n");
    for &address in &program.functions {
        writeln!(output, "    case {}:", constant(address)).unwrap();
    }
    output.push_str("        return 1;\n    default: return 0;\n    }\n}\n");

    let (a, b) = program.architecture.args();
    let (sp, lr) = match program.architecture {
        Isa::Aarch64 => (31, Register::Gpr(30)),
        Isa::PowerPc => (1, Register::Link),
    };
    writeln!(
        output,
        "\nHoloResult holo_recompiled_program(uint64_t a, uint64_t b)\n\
         {{\n    HoloGuest g = {{0}};\n    uint64_t pc = {};\n    int fault = HOLO_OK;\n\
             \x20   g.r[{a}] = a;\n    g.r[{b}] = b;\n    g.r[{sp}] = HOLO_STACK_BASE + HOLO_STACK_BYTES - 256;\n\
             \x20   {} = {};",
        constant(program.entry), register(lr), constant(ROOT_RETURN),
    ).unwrap();
    if program.image.mapped_bytes != 0 {
        writeln!(output,
            "    g.image = calloc({}, 1);\n    if (g.image == NULL) {{ fault = HOLO_ALLOCATION; goto done; }}",
            program.image.mapped_bytes).unwrap();
        for (index, region) in program.image.segments.iter().enumerate() {
            if !region.data.is_empty() {
                writeln!(
                    output,
                    "    memcpy(g.image + {}, holo_initial_{index}, sizeof(holo_initial_{index}));",
                    region.buffer_offset
                )
                .unwrap();
            }
        }
    }
    output.push_str(
        "    while (g.steps < UINT64_C(1000000)) {\n        ++g.steps;\n        switch (pc) {\n",
    );
    for instruction in &program.instructions {
        writeln!(
            output,
            "        case {}: {{ /* 0x{:08x} */",
            constant(instruction.address),
            instruction.encoding
        )
        .unwrap();
        let terminated = emit(
            &mut output,
            instruction.op,
            instruction.address + 4,
            lr,
            program.architecture,
        );
        if !terminated {
            writeln!(
                output,
                "            pc = {};",
                constant(instruction.address + 4)
            )
            .unwrap();
        }
        output.push_str("            break;\n        }\n");
    }
    writeln!(
        output,
        "        default: fault = HOLO_ADDRESS; goto done;\n\
         \x20       }}\n    }}\n    fault = HOLO_BUDGET;\n\
         done: {{\n        HoloResult result = {{g.r[{a}], pc, g.steps, fault}};\n        free(g.image);\n        return result;\n    }}\n}}\n\
         \n#ifndef HOLO_NO_MAIN\nint main(int argc, char **argv)\n{{\n\
         \x20   uint64_t a = 0, b = 0;\n\
         \x20   if (argc > 3 || (argc > 1 && !holo_parse(argv[1], &a)) || (argc > 2 && !holo_parse(argv[2], &b))) {{\n\
         \x20       fputs(\"Usage: program [u64-a] [u64-b]\\n\", stderr);\n        return 1;\n    }}\n\
         \x20   return holo_print(holo_recompiled_program(a, b));\n}}\n#endif",
    ).unwrap();
    output
}

fn emit_image(output: &mut String, program: &Program) {
    writeln!(
        output,
        "\n#define HOLO_IMAGE_REGIONS {}u",
        program.image.segments.len()
    )
    .unwrap();
    output.push_str("static const HoloImageRange holo_regions[] = {\n");
    if program.image.segments.is_empty() {
        output.push_str("    {0}\n");
    }
    for region in &program.image.segments {
        writeln!(
            output,
            "    {{{}, {}u, {}u, {}, {}}},",
            constant(region.address),
            region.size,
            region.buffer_offset,
            u8::from(region.readable),
            u8::from(region.writable)
        )
        .unwrap();
    }
    output.push_str("};\n");
    for (index, region) in program.image.segments.iter().enumerate() {
        if region.data.is_empty() {
            continue;
        }
        writeln!(
            output,
            "static const unsigned char holo_initial_{index}[] = {{"
        )
        .unwrap();
        for row in region.data.chunks(16) {
            output.push_str("    ");
            for byte in row {
                write!(output, "0x{byte:02x},").unwrap();
            }
            output.push('\n');
        }
        output.push_str("};\n");
    }
}

fn emit(output: &mut String, op: Op, next: u64, lr: Register, isa: Isa) -> bool {
    match op {
        Op::Nop => {}
        Op::Set { dst, value } => assign(output, dst, value_c(value)),
        Op::Insert {
            dst,
            mask,
            value,
            width,
        } => {
            let expression = format!(
                "({} & {}) | {}",
                register(dst),
                constant(mask),
                constant(value)
            );
            assign(output, dst, narrow(width, expression));
        }
        Op::ArmWord { dst, expression } => assign(output, dst, expression.program_c()),
        Op::Binary {
            dst,
            op,
            left,
            right,
            width,
            flags,
        } => {
            let lhs = narrow(width, value_c(left));
            let rhs = narrow(width, value_c(right));
            if flags {
                writeln!(output, "            uint64_t a = {lhs}, b = {rhs};").unwrap();
                let value = narrow(width, format!("a {} b", symbol(op)));
                let sub = u8::from(matches!(op, Binary::Sub));
                writeln!(output, "            uint64_t v = {value};\n            g.nzcv = holo_nzcv(a, b, v, {}, {sub});", constant(sign_bit(width))).unwrap();
                assign(output, dst, "v");
            } else {
                let expr = narrow(width, format!("({lhs}) {} ({rhs})", symbol(op)));
                let expr = if matches!(width, Width::SignedWord) {
                    format!("((uint64_t)({expr}) ^ UINT64_C(0x80000000)) - UINT64_C(0x80000000)")
                } else {
                    expr
                };
                assign(output, dst, expr);
            }
        }
        Op::ComparePower {
            left,
            right,
            width,
            signed,
        } => {
            let lhs = narrow(width, value_c(left));
            let rhs = narrow(width, value_c(right));
            let msb = constant(if signed { sign_bit(width) } else { 0 });
            writeln!(output,
                "            uint64_t a = ({lhs}) ^ {msb}, b = ({rhs}) ^ {msb};\n            g.cr = a < b ? 1u : a > b ? 2u : 4u;").unwrap();
        }
        Op::Transfer {
            load,
            reg,
            pair,
            size,
            address,
        } => {
            writeln!(
                output,
                "            uint64_t base = {};",
                value_c(address.base)
            )
            .unwrap();
            let delta = constant(address.displacement as u64);
            let effective = if address.update == Update::After {
                "base".to_owned()
            } else {
                format!("base + {delta}")
            };
            let count = if pair.is_some() { 2 } else { 1 };
            let write = u8::from(!load);
            writeln!(output,
                "            unsigned char *mem = holo_memory(&g, holo_regions, HOLO_IMAGE_REGIONS, {effective}, {size}, {count}, {write});\n\
                 \x20           if (mem == NULL) {{ fault = HOLO_MEMORY; goto done; }}").unwrap();
            for (index, register) in [Some(reg), pair].into_iter().flatten().enumerate() {
                let pos = index * usize::from(size);
                if load {
                    assign(output, register, format!("holo_load(mem + {pos}, {size})"));
                } else {
                    writeln!(
                        output,
                        "            holo_store(mem + {pos}, {size}, {});",
                        self::register(register)
                    )
                    .unwrap();
                }
            }
            if address.update != Update::None {
                let Value::Reg(base) = address.base else {
                    unreachable!("validated write-back base")
                };
                assign(output, base, format!("base + {delta}"));
            }
        }
        Op::Float {
            dst,
            op,
            left,
            right,
        } => {
            let code = match op {
                Binary::Add => 0,
                Binary::Sub => 1,
                _ => 2,
            };
            writeln!(output, "            if (!holo_float({}, {}, {code}, &{})) {{ fault = HOLO_FLOAT; goto done; }}",
                register(left), register(right), register(dst)).unwrap();
        }
        Op::Branch { condition, target } => {
            writeln!(
                output,
                "            pc = ({}) ? {} : {};",
                condition_c(condition),
                constant(target),
                constant(next)
            )
            .unwrap();
            return true;
        }
        Op::Jump { target, call } => {
            let pc = match target {
                Target::Direct(address) => constant(address),
                Target::Register(reg) => branch_register(reg, isa),
            };
            writeln!(output, "            pc = {pc};").unwrap();
            if matches!(target, Target::Register(_)) {
                output.push_str("            if (!holo_indirect_target(pc)) { fault = HOLO_ADDRESS; goto done; }\n");
            }
            if call {
                assign(output, lr, constant(next));
            }
            return true;
        }
        Op::Return { reg } => {
            writeln!(
                output,
                "            pc = {};\n            if (pc == {}) goto done;",
                branch_register(reg, isa),
                constant(ROOT_RETURN)
            )
            .unwrap();
            return true;
        }
    }
    false
}

fn condition_c(condition: Condition) -> String {
    match condition {
        Condition::ArmFlags(cond) => format!("holo_arm_cond(g.nzcv, {cond})"),
        Condition::PowerFlag { bit, set } => {
            format!("((g.cr >> {bit}) & 1u) == {}u", u8::from(set))
        }
        Condition::Zero { value, width, zero } => {
            format!(
                "({}) {} 0",
                narrow(width, value_c(value)),
                if zero { "==" } else { "!=" }
            )
        }
        Condition::Bit { value, bit, set } => {
            format!("(({} >> {bit}) & 1u) == {}u", value_c(value), u8::from(set))
        }
    }
}

fn assign(output: &mut String, dst: Register, source: impl std::fmt::Display) {
    if dst != Register::Zero {
        writeln!(output, "            {} = {source};", register(dst)).unwrap();
    }
}

fn narrow(width: Width, value: String) -> String {
    match width {
        Width::Double => value,
        Width::Word | Width::SignedWord => format!("(uint32_t)({value})"),
    }
}

fn sign_bit(width: Width) -> u64 {
    if matches!(width, Width::Double) {
        1 << 63
    } else {
        1 << 31
    }
}

fn symbol(op: Binary) -> char {
    match op {
        Binary::Add => '+',
        Binary::Sub => '-',
        Binary::Mul => '*',
        Binary::And => '&',
        Binary::Or => '|',
        Binary::Xor => '^',
    }
}

fn branch_register(reg: Register, isa: Isa) -> String {
    match isa {
        Isa::Aarch64 => register(reg),
        Isa::PowerPc => format!("{} & ~UINT64_C(3)", register(reg)),
    }
}

fn register(reg: Register) -> String {
    match reg {
        Register::Gpr(n) => format!("g.r[{n}]"),
        Register::Fpr(n) => format!("g.f[{n}]"),
        Register::Link => "g.lr".to_owned(),
        Register::Count => "g.ctr".to_owned(),
        Register::Zero => "UINT64_C(0)".to_owned(),
    }
}

fn value_c(value: Value) -> String {
    match value {
        Value::Imm(value) => constant(value),
        Value::Reg(reg) => register(reg),
    }
}

fn constant(value: u64) -> String {
    format!("UINT64_C({value:#x})")
}
