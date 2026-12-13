use super::*;
use crate::{
    Lifter, Options,
    aarch64::Decoder,
    block::{BlockProfile, CompilationPlan, CompiledBlock, Features},
};

const PC: GuestAddress = GuestAddress(0x4_0000);

/// MADD (MSUB with `subtract`) Rd, Rn, Rm, Ra; MUL and MNEG are Ra = XZR.
fn multiply_add(wide: bool, subtract: bool, d: u32, n: u32, m: u32, a: u32) -> u32 {
    let form = if wide { 0x9b00_0000 } else { 0x1b00_0000 };
    form | m << 16 | u32::from(subtract) << 15 | a << 10 | n << 5 | d
}

/// ADD Rd, Rn, Rm (shifted register, LSL #0).
fn add(wide: bool, d: u32, n: u32, m: u32) -> u32 {
    (if wide { 0x8b00_0000 } else { 0x0b00_0000 }) | m << 16 | n << 5 | d
}

/// EOR Rd, Rn, Rm (shifted register, LSL #0).
fn eor(wide: bool, d: u32, n: u32, m: u32) -> u32 {
    (if wide { 0xca00_0000 } else { 0x4a00_0000 }) | m << 16 | n << 5 | d
}

fn compile(words: &[u32], target: TargetCpu, profile: BlockProfile) -> CompiledBlock {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    CompilationPlan::new(&bytes, PC, &Options::new(profile, target))
        .unwrap()
        .compile()
        .unwrap()
}

/// What the A64 instruction `word` (one of the forms above) does to `x`.
fn reference(x: &mut [u64; 31], word: u32) {
    let wide = word >> 31 != 0;
    let mask = if wide { u64::MAX } else { u64::from(u32::MAX) };
    let read = |x: &[u64; 31], r: u32| x.get(r as usize).copied().unwrap_or(0) & mask;
    let (d, n, m) = (word & 31, (word >> 5) & 31, (word >> 16) & 31);
    let (left, right) = (read(x, n), read(x, m));
    let value = match word & 0x7f00_0000 {
        0x1b00_0000 => {
            let accumulator = read(x, (word >> 10) & 31);
            let product = left.wrapping_mul(right);
            if word & 1 << 15 != 0 {
                accumulator.wrapping_sub(product)
            } else {
                accumulator.wrapping_add(product)
            }
        }
        0x0b00_0000 => left.wrapping_add(right),
        0x4a00_0000 => left ^ right,
        _ => unreachable!("{word:08x}"),
    };
    if d != 31 {
        x[d as usize] = value & mask;
    }
}

#[test]
fn a_pinned_product_forms_in_its_destination_register() {
    let system = BlockProfile::new(Features::SYSTEM_MODE);
    // X0, X1, X8, X16 and X19 are pinned (`pinned::PINNED`).
    for (word, instructions) in [
        // MUL X0, X1, X8: MOV R15, RBP; IMUL R15, RSI.
        (multiply_add(true, false, 0, 1, 8, 31), 2),
        // MUL X0, X0, X8: IMUL R15, RSI.
        (multiply_add(true, false, 0, 0, 8, 31), 1),
        // MUL W0, W8, W0: IMUL R15D, ESI.
        (multiply_add(false, false, 0, 8, 0, 31), 1),
        // MADD X19, X0, X1, X16: MOV, IMUL, ADD.
        (multiply_add(true, false, 19, 0, 1, 16), 3),
    ] {
        let Operation::IntegerMath(operand) = Decoder.lift(PC, word).unwrap().operation else {
            panic!("decoded {word:08x}");
        };
        let mut code = Code::pinned();
        emit(&mut code, &operand, TargetCpu::Baseline);
        assert_eq!(code.instructions(), instructions, "{word:08x}");
        let block = compile(&[word], TargetCpu::Baseline, system);
        assert!(block.native.x86_64_code.starts_with(&code), "{word:08x}");
        assert!(block.fault_recovery.is_empty());
    }
}

#[cfg(all(target_arch = "x86_64", any(target_os = "linux", target_os = "macos")))]
fn state() -> crate::GuestState {
    crate::GuestState {
        x: core::array::from_fn(|r| {
            0x9e37_79b9_7f4a_7c15u64
                .rotate_left(7 * r as u32)
                .wrapping_mul(r as u64 + 3)
        }),
        sp: 0x1234_5678_9000,
        nzcv: 0x6000_0000,
        ..Default::default()
    }
}

/// Each block runs in frame code and in pinned code on every target and
/// leaves the registers the instructions' definitions give.
#[cfg(all(target_arch = "x86_64", any(target_os = "linux", target_os = "macos")))]
fn check(words: &[u32]) {
    use crate::x86_64::{native::run, pinned};
    let system = BlockProfile::new(Features::SYSTEM_MODE);
    for profile in [BlockProfile::ORDINARY, system] {
        for target in [
            TargetCpu::Baseline,
            TargetCpu::Baseline.with_data_independent_timing(),
            TargetCpu::detect(),
        ] {
            let block = compile(words, target, profile);
            assert_eq!(
                block.source_bytes,
                4 * words.len(),
                "{words:08x?} compiled whole"
            );
            let code = if profile == system {
                pinned::entered(&block.native.x86_64_code)
            } else {
                block.native.x86_64_code
            };
            let mut state = state();
            let mut expected = state.clone();
            for &word in words {
                reference(&mut expected.x, word);
            }
            assert_eq!(run(&code, &mut state), PC.0 + 4 * words.len() as u64);
            assert_eq!(state, expected, "{words:08x?}, {profile:?}, {target:?}");
        }
    }
}

#[cfg(all(target_arch = "x86_64", any(target_os = "linux", target_os = "macos")))]
#[test]
fn products_match_their_definitions_for_every_register_alias() {
    // Pinned (0, 1, 8, 16, 19), frame (2, 3, 17) and XZR (31).
    const REGISTERS: [u32; 9] = [0, 1, 8, 16, 19, 2, 3, 17, 31];
    for wide in [false, true] {
        for subtract in [false, true] {
            for &d in &REGISTERS {
                for &n in &REGISTERS {
                    for &m in &[0, 8, 2, 31, n, d] {
                        for &a in &[31, 0, 16, 3, d, n] {
                            check(&[multiply_add(wide, subtract, d, n, m, a)]);
                        }
                    }
                }
            }
        }
    }
}

/// Products inside a run of locals (`pinned::Span`), where a block keeps
/// frame registers in host registers between its instructions, as in a
/// hash's round.
#[cfg(all(target_arch = "x86_64", any(target_os = "linux", target_os = "macos")))]
#[test]
fn products_in_a_run_of_locals_match_their_definitions() {
    for wide in [false, true] {
        check(&[
            eor(wide, 10, 0, 10),
            multiply_add(wide, false, 0, 10, 9, 31),
            add(wide, 9, 9, 0),
            multiply_add(wide, false, 11, 9, 10, 11),
            multiply_add(wide, false, 9, 9, 9, 31),
            multiply_add(wide, true, 12, 11, 9, 12),
            multiply_add(wide, false, 10, 12, 0, 10),
            eor(wide, 1, 10, 11),
        ]);
    }
}
