//! Finds the game's native command handlers and the hash each answers to.
//!
//! A handler takes one pointer to a call context:
//!
//! ```text
//! struct Context { args: *mut u64, ret: *mut u64, argc: i32, retc: u32 }
//! ```
//!
//! and every handler starts by testing `argc`. When it is negative, the
//! handler stores its own 64-bit hash through `args` before carrying on:
//!
//! ```text
//!     cmp  dword ptr [rcx+10h], 0
//!     js   report
//! body:
//!     ...
//! report:
//!     mov  rax, [rsi]            ; args
//!     mov  rcx, 3D4E6E6637D30DF7h
//!     mov  [rax], rcx
//!     jmp  body
//! ```
//!
//! Nothing in the executable points at the handlers statically, so the scan
//! reads the hash out of every function that has this shape. Functions come
//! from two places: the exception directory, which lists each function with
//! unwind data, and the 16-byte boundaries of the code sections, where the
//! leaf handlers sit (a function that never touches the stack has no unwind
//! data). No address is taken on trust from a catalog, which keeps the result
//! valid for builds nobody has mapped yet.

use std::collections::HashMap;
use std::fmt;

use crate::pe::{DIR_EXCEPTION, ImageView};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeEntry {
    pub hash: u64,
    /// RVA of the handler's first instruction.
    pub rva: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeScan {
    /// One entry per handler, ordered by RVA.
    pub entries: Vec<NativeEntry>,
    /// Functions of the exception directory that were looked at.
    pub functions_examined: usize,
}

impl NativeScan {
    /// Handlers by hash. `Err` names a hash that two handlers claim.
    pub fn by_hash(&self) -> Result<HashMap<u64, u32>, u64> {
        let mut map = HashMap::with_capacity(self.entries.len());
        for entry in &self.entries {
            if map.insert(entry.hash, entry.rva).is_some() {
                return Err(entry.hash);
            }
        }
        Ok(map)
    }

    /// One number for the whole result (FNV-1a over every hash and RVA), to
    /// compare a scan of the running game with a scan of the file.
    pub fn fingerprint(&self) -> u64 {
        let bytes = self.entries.iter().flat_map(|entry| {
            entry
                .hash
                .to_le_bytes()
                .into_iter()
                .chain(entry.rva.to_le_bytes())
        });
        bytes.fold(0xCBF2_9CE4_8422_2325, |state, byte| {
            (state ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    NoExceptionDirectory,
    ExceptionDirectoryUnreadable,
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ScanError::NoExceptionDirectory => "the image has no exception directory",
            ScanError::ExceptionDirectoryUnreadable => "the exception directory is not readable",
        })
    }
}

impl std::error::Error for ScanError {}

pub fn scan(image: &ImageView<'_>) -> Result<NativeScan, ScanError> {
    let dir = image
        .headers()
        .directory(DIR_EXCEPTION)
        .ok_or(ScanError::NoExceptionDirectory)?;
    let table = image
        .slice(dir.rva, dir.size as usize)
        .ok_or(ScanError::ExceptionDirectoryUnreadable)?;

    let mut entries = Vec::new();
    // RUNTIME_FUNCTION: begin, end, unwind info, all RVAs.
    let mut unwound: Vec<(u32, u32)> = table
        .chunks_exact(12)
        .map(|function| {
            let rva = |at: usize| u32::from_le_bytes(function[at..at + 4].try_into().unwrap());
            (rva(0), rva(4))
        })
        .collect();
    unwound.sort_unstable();

    let mut functions_examined = 0;
    for &(begin, end) in &unwound {
        let Some(code) = image.slice_from(begin) else {
            continue;
        };
        functions_examined += 1;
        let len = (end.saturating_sub(begin) as usize).min(code.len());
        if let Some(hash) = handler_hash(code, len) {
            entries.push(NativeEntry { hash, rva: begin });
        }
    }

    // A 16-byte boundary inside a function with unwind data is not a function
    // start, even when that function's own `argc` test happens to sit there.
    let has_unwind_data = |rva: u32| {
        let at = unwound.partition_point(|&(begin, _)| begin <= rva);
        at.checked_sub(1)
            .is_some_and(|index| rva < unwound[index].1)
    };
    for section in &image.headers().sections {
        if section.characteristics & SECTION_EXECUTE == 0 {
            continue;
        }
        let Some(code) = image.slice_from(section.rva) else {
            continue;
        };
        for offset in (0..code.len()).step_by(FUNCTION_ALIGNMENT) {
            // A leaf has no prologue: the `argc` test is its first instruction.
            let rva = section.rva + offset as u32;
            if let Some(hash) = handler_hash(&code[offset..], 1).filter(|_| !has_unwind_data(rva)) {
                entries.push(NativeEntry { hash, rva });
            }
        }
    }

    entries.sort_by_key(|entry| entry.rva);
    Ok(NativeScan {
        entries,
        functions_examined,
    })
}

const SECTION_EXECUTE: u32 = 0x2000_0000;
/// The compiler starts every function on a 16-byte boundary.
const FUNCTION_ALIGNMENT: usize = 16;

/// How far into a function the `argc` test can sit: past the pushes, the
/// stack adjustment and up to ten saved XMM registers, before any real work.
const PROLOGUE_WINDOW: usize = 160;
/// Room between the test and its `js` for register moves, which leave the
/// flags alone.
const JUMP_WINDOW: usize = 24;

/// The hash of the handler starting at `code[0]`, if it is one. `len` is the
/// function's length; `code` may run past it, because the compiler is free to
/// place the reporting block outside the function's own range.
pub fn handler_hash(code: &[u8], len: usize) -> Option<u64> {
    let window = len.min(code.len()).min(PROLOGUE_WINDOW);
    (0..window).find_map(|at| {
        let after_test = at + argc_test_len(&code[at..])?;
        (after_test..(after_test + JUMP_WINDOW).min(code.len()))
            .find_map(|jump| report_block_hash(code.get(js_target(code, jump)?..)?))
    })
}

/// Length of `cmp dword ptr [reg+10h], 0` at the start of `code`.
fn argc_test_len(code: &[u8]) -> Option<usize> {
    let (extended, rest) = match code {
        [0x41, rest @ ..] => (true, rest),
        _ => (false, code),
    };
    let prefix = usize::from(extended);
    match rest {
        // mod = 01 (disp8), reg = /7 (cmp), rm = base register.
        [0x83, modrm, 0x10, 0x00, ..] if modrm & 0xF8 == 0x78 && modrm & 7 != 4 => Some(prefix + 4),
        // r12 as the base needs a SIB byte. Without REX.B this is rsp: a local.
        [0x83, 0x7C, 0x24, 0x10, 0x00, ..] if extended => Some(prefix + 5),
        _ => None,
    }
}

/// Where the `js` at `code[at]` lands, for the short and the near form.
fn js_target(code: &[u8], at: usize) -> Option<usize> {
    let (next, offset) = match code.get(at..)? {
        [0x78, rel, ..] => (at + 2, i64::from(*rel as i8)),
        [0x0F, 0x88, a, b, c, d, ..] => (at + 6, i64::from(i32::from_le_bytes([*a, *b, *c, *d]))),
        _ => return None,
    };
    usize::try_from(next as i64 + offset).ok()
}

/// The hash stored by a reporting block: load `args`, materialise the hash,
/// store it. The compiler emits the load and the constant in either order.
fn report_block_hash(code: &[u8]) -> Option<u64> {
    let load_first = || {
        let load = MemoryMove::decode(code, LOAD)?;
        let (hash_reg, hash) = decode_movabs(&code[load.len..])?;
        let store = MemoryMove::decode(&code[load.len + MOVABS_LEN..], STORE)?;
        (store.base == load.reg && store.reg == hash_reg).then_some(hash)
    };
    let constant_first = || {
        let (hash_reg, hash) = decode_movabs(code)?;
        let load = MemoryMove::decode(&code[MOVABS_LEN..], LOAD)?;
        let store = MemoryMove::decode(&code[MOVABS_LEN + load.len..], STORE)?;
        (store.base == load.reg && store.reg == hash_reg && load.reg != hash_reg).then_some(hash)
    };
    load_first().or_else(constant_first)
}

const LOAD: u8 = 0x8B;
const STORE: u8 = 0x89;
const MOVABS_LEN: usize = 10;

/// `mov reg, imm64`: the register and the constant.
fn decode_movabs(code: &[u8]) -> Option<(u8, u64)> {
    match code {
        [rex @ (0x48 | 0x49), opcode, imm @ ..] if opcode & 0xF8 == 0xB8 => {
            let reg = (opcode & 7) | ((rex & 1) << 3);
            Some((reg, u64::from_le_bytes(imm.get(..8)?.try_into().unwrap())))
        }
        _ => None,
    }
}

/// A 64-bit `mov` between a register and `[base]`, with no index and no
/// displacement.
struct MemoryMove {
    len: usize,
    reg: u8,
    base: u8,
}

impl MemoryMove {
    fn decode(code: &[u8], opcode: u8) -> Option<Self> {
        let &[rex, op, modrm, ..] = code else {
            return None;
        };
        // REX.W set, REX.X clear.
        if rex & 0xFA != 0x48 || op != opcode {
            return None;
        }
        let rm = modrm & 7;
        let mut len = 3;
        if rm == 4 {
            // rsp or r12 as the base: a SIB byte that names no index.
            if *code.get(len)? != 0x24 {
                return None;
            }
            len += 1;
        }
        match modrm >> 6 {
            // rm = 5 here is RIP-relative, not a register base.
            0 if rm != 5 => {}
            // rbp or r13 as the base can only be written with a displacement.
            1 if *code.get(len)? == 0 => len += 1,
            _ => return None,
        }
        Some(Self {
            len,
            reg: ((modrm >> 3) & 7) | ((rex & 4) << 1),
            base: rm | ((rex & 1) << 3),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe::{DataDirectory, PeHeaders, Section};

    const HASH: u64 = 0x1122_3344_5566_7788;

    /// A handler laid out the way the compiler lays out the common case.
    fn handler(report: &[u8]) -> Vec<u8> {
        let mut code = vec![
            0x56, // push rsi
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
            0x83, 0x79, 0x10, 0x00, // cmp dword ptr [rcx+10h], 0
            0x48, 0x89, 0xCE, // mov rsi, rcx
            0x78, 0x00, // js report (patched below)
        ];
        let body_start = code.len();
        code.extend_from_slice(&[0x48, 0x8B, 0x4E, 0x08]); // mov rcx, [rsi+8]
        code.extend_from_slice(&[0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xC3]); // epilogue
        code[body_start - 1] = (code.len() - body_start) as u8;
        code.extend_from_slice(report);
        code.extend_from_slice(&[0xEB, 0x00]); // jmp body (target irrelevant here)
        code
    }

    fn movabs(rex: u8, opcode: u8) -> Vec<u8> {
        let mut code = vec![rex, opcode];
        code.extend_from_slice(&HASH.to_le_bytes());
        code
    }

    #[test]
    fn reads_the_hash_of_a_typical_handler() {
        // mov rax, [rsi]; mov rcx, HASH; mov [rax], rcx
        let report = [
            &[0x48, 0x8B, 0x06][..],
            &movabs(0x48, 0xB9),
            &[0x48, 0x89, 0x08],
        ]
        .concat();
        let code = handler(&report);
        assert_eq!(handler_hash(&code, code.len()), Some(HASH));
    }

    #[test]
    fn accepts_the_constant_before_the_load_and_extended_registers() {
        // mov r9, HASH; mov rax, [r12]; mov [rax], r9
        let report = [
            &movabs(0x49, 0xB9)[..],
            &[0x49, 0x8B, 0x04, 0x24],
            &[0x4C, 0x89, 0x08],
        ]
        .concat();
        let code = handler(&report);
        assert_eq!(handler_hash(&code, code.len()), Some(HASH));
    }

    #[test]
    fn follows_a_near_jump_to_a_block_outside_the_function() {
        let mut code = vec![0x83, 0x79, 0x10, 0x00, 0x0F, 0x88, 0, 0, 0, 0, 0xC3];
        let function_len = code.len();
        code.resize(0x200, 0xCC);
        let target = code.len();
        code[6..10].copy_from_slice(&((target - 10) as i32).to_le_bytes());
        code.extend_from_slice(&[0x48, 0x8B, 0x01]); // mov rax, [rcx]
        code.extend_from_slice(&movabs(0x48, 0xBA)); // mov rdx, HASH
        code.extend_from_slice(&[0x48, 0x89, 0x10]); // mov [rax], rdx
        assert_eq!(handler_hash(&code, function_len), Some(HASH));
    }

    #[test]
    fn rejects_a_store_through_another_register() {
        // mov rax, [rsi]; mov rcx, HASH; mov [rdx], rcx
        let report = [
            &[0x48, 0x8B, 0x06][..],
            &movabs(0x48, 0xB9),
            &[0x48, 0x89, 0x0A],
        ]
        .concat();
        let code = handler(&report);
        assert_eq!(handler_hash(&code, code.len()), None);
    }

    #[test]
    fn rejects_functions_without_the_argc_test() {
        let report = [
            &[0x48, 0x8B, 0x06][..],
            &movabs(0x48, 0xB9),
            &[0x48, 0x89, 0x08],
        ]
        .concat();
        let mut code = handler(&report);
        code[8] = 0x18; // the test now reads [rcx+18h]
        assert_eq!(handler_hash(&code, code.len()), None);
        // A test of a stack slot is not a test of the context.
        let local = [0x83, 0x7C, 0x24, 0x10, 0x00, 0x78, 0x00];
        assert_eq!(handler_hash(&local, local.len()), None);
        assert_eq!(handler_hash(&[], 0), None);
    }

    #[test]
    fn scan_finds_handlers_with_and_without_unwind_data() {
        // mov rax, [rcx]; mov rdx, HASH; mov [rax], rdx
        let report = [
            &[0x48, 0x8B, 0x01][..],
            &movabs(0x48, 0xBA),
            &[0x48, 0x89, 0x10],
        ]
        .concat();
        // A leaf: cmp dword ptr [rcx+10h], 0; js report; ret; report.
        let leaf = [&[0x83, 0x79, 0x10, 0x00, 0x78, 0x01, 0xC3][..], &report].concat();

        let framed = handler(
            &[
                &[0x48, 0x8B, 0x06][..],
                &movabs(0x48, 0xB9),
                &[0x48, 0x89, 0x08],
            ]
            .concat(),
        );
        let mut text = framed.clone();
        text.resize(0x40, 0xCC);
        text.extend_from_slice(&leaf);
        // The same bytes off a function boundary are not a function.
        text.resize(0x88, 0xCC);
        text.extend_from_slice(&leaf);
        // Nor are they one inside a function with unwind data, whose own test
        // lands on a boundary after a 16-byte prologue.
        text.resize(0xC0, 0xCC);
        text.extend_from_slice(&[0x90; 16]);
        text.extend_from_slice(&leaf);
        let aligned_end = text.len() as u32;

        let mut pdata = Vec::new();
        for value in [
            0x1000u32,
            0x1000 + framed.len() as u32,
            0,
            0x10C0,
            0x1000 + aligned_end,
            0,
        ] {
            pdata.extend_from_slice(&value.to_le_bytes());
        }

        let mut directories = vec![DataDirectory::default(); 16];
        directories[DIR_EXCEPTION] = DataDirectory {
            rva: 0x3000,
            size: pdata.len() as u32,
        };
        let headers = PeHeaders {
            time_date_stamp: 0,
            image_base: 0x1_4000_0000,
            entry_point: 0,
            size_of_image: 0x4000,
            size_of_headers: 0x400,
            directories,
            sections: vec![Section {
                name: ".text".to_owned(),
                rva: 0x1000,
                virtual_size: text.len() as u32,
                raw_offset: 0,
                raw_size: text.len() as u32,
                characteristics: SECTION_EXECUTE,
            }],
        };
        let image =
            ImageView::from_ranges(headers, vec![(0x1000, &text[..]), (0x3000, &pdata[..])]);

        let scan = scan(&image).unwrap();
        assert_eq!(
            scan.entries,
            [0x1000, 0x1040, 0x10C0].map(|rva| NativeEntry { hash: HASH, rva })
        );
        assert_eq!(scan.functions_examined, 2);
        assert_eq!(scan.by_hash(), Err(HASH));
    }
}
