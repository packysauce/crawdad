//! Checked Pocket PMP encoding and an opt-in, injectable CSR installer.
//!
//! This backend installs one region at a time. It does not cover gaps, replace entries,
//! or install anything at boot. Locked M-mode entries cannot be changed until reset.

use super::{
    BackendFailure, BackendOutcome, Capabilities, CapabilityError, InstallEffect, PolicyRequest,
    ProtectionBackend, Region, Rights,
};
use isa::pmp::{self, Entry};

const LOCK: u8 = 0x80;
const TOR: u8 = 0x08;
const NA4: u8 = 0x10;
const NAPOT: u8 = 0x18;

const RIGHTS: &[Rights] = &[
    Rights::new(false, false, false),
    Rights::new(false, false, true),
    Rights::new(true, false, false),
    Rights::new(true, false, true),
    Rights::new(true, true, false),
    Rights::new(true, true, true),
];

/// A request for irreversible, locked M-mode enforcement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    MachineLocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeError {
    Rights,
    Alignment,
    AddressWidth,
    Overlap,
    Capacity,
}

/// A complete ordered entry layout; unused entries are OFF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    pub entries: [Entry; pmp::ENTRIES],
    pub len: usize,
}

/// Encode non-overlapping regions exactly, using NA4, NAPOT, or a two-entry TOR.
///
/// Unlocked encodings are useful for modeling, but do not enforce rights in M-mode.
pub fn encode(
    policies: &[PolicyRequest<Context>],
    capacity: usize,
    locked: bool,
) -> Result<Encoding, EncodeError> {
    if capacity > pmp::ENTRIES {
        return Err(EncodeError::Capacity);
    }
    let mut result = Encoding {
        entries: [Entry::OFF; pmp::ENTRIES],
        len: 0,
    };
    for (i, policy) in policies.iter().enumerate() {
        if policies[..i]
            .iter()
            .any(|other| overlaps(policy.region, other.region))
        {
            return Err(EncodeError::Overlap);
        }
        let (entries, count) = encode_one(policy.region, policy.rights, locked)?;
        if result.len + count > capacity {
            return Err(EncodeError::Capacity);
        }
        result.entries[result.len..result.len + count].copy_from_slice(&entries[..count]);
        result.len += count;
    }
    Ok(result)
}

fn overlaps(a: Region, b: Region) -> bool {
    u128::from(a.base()) < b.end() && u128::from(b.base()) < a.end()
}

fn encode_one(
    region: Region,
    rights: Rights,
    locked: bool,
) -> Result<([Entry; 2], usize), EncodeError> {
    if !RIGHTS.contains(&rights) {
        return Err(EncodeError::Rights);
    }
    if region.end() > (1u128 << pmp::PHYSICAL_ADDRESS_BITS) {
        return Err(EncodeError::AddressWidth);
    }
    let base = region.base();
    let size = region.size();
    if !base.is_multiple_of(4) || !size.is_multiple_of(4) {
        return Err(EncodeError::Alignment);
    }
    let permissions = u8::from(rights.read)
        | (u8::from(rights.write) << 1)
        | (u8::from(rights.execute) << 2)
        | if locked { LOCK } else { 0 };
    let mut entries = [Entry::OFF; 2];
    if size == 4 {
        entries[0] = Entry {
            cfg: permissions | NA4,
            addr: base >> 2,
        };
        Ok((entries, 1))
    } else if size.is_power_of_two() && base.is_multiple_of(size) {
        entries[0] = Entry {
            cfg: permissions | NAPOT,
            addr: (base >> 2) | ((size >> 3) - 1),
        };
        Ok((entries, 1))
    } else {
        // The exclusive top must fit in pmpaddr, not merely in the physical space.
        let top = region.end() >> 2;
        if top > u128::from(pmp::ADDRESS_MASK) {
            return Err(EncodeError::AddressWidth);
        }
        entries[0].addr = base >> 2;
        entries[1] = Entry {
            cfg: permissions | TOR,
            addr: top as u64,
        };
        Ok((entries, 2))
    }
}

/// CSR transport for the installer. Implementations must provide exclusive, coherent access
/// to the entire Pocket PMP bank throughout an installation.
pub trait CsrAccess {
    fn read_config(&mut self, index: usize) -> u32;
    fn read_address(&mut self, index: usize) -> u32;
    fn write_config(&mut self, index: usize, value: u32);
    fn write_address(&mut self, index: usize, value: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Register {
    Config(usize),
    Address(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Encode(EncodeError),
    InvalidState,
    Overlap,
    Capacity,
    Readback {
        register: Register,
        expected: u32,
        actual: u32,
    },
}

/// Installs only locked M-mode policies, leaving all other PMP entries intact.
pub struct Backend<T> {
    csr: T,
}

impl<T> Backend<T> {
    pub const fn new(csr: T) -> Self {
        Self { csr }
    }

    pub fn into_inner(self) -> T {
        self.csr
    }
}

impl<T: CsrAccess> ProtectionBackend for Backend<T> {
    type Context = Context;
    type Error = Error;

    fn capabilities(&self, _: &Context) -> Result<Capabilities, CapabilityError> {
        Ok(Capabilities {
            rights: RIGHTS,
            address_bits: pmp::PHYSICAL_ADDRESS_BITS as u8,
            granularity: 4,
        })
    }

    fn install(
        &mut self,
        requested: PolicyRequest<Context>,
    ) -> Result<BackendOutcome<Context>, BackendFailure<Context, Error>> {
        let fail = |error, effect| BackendFailure { error, effect };
        let layout = encode(core::slice::from_ref(&requested), pmp::ENTRIES, true)
            .map_err(|e| fail(Error::Encode(e), InstallEffect::NotApplied))?;
        let mut cfg = [0u32; pmp::CONFIG_CSRS];
        let mut addr = [0u32; pmp::ENTRIES];
        for (i, value) in cfg.iter_mut().enumerate() {
            *value = self.csr.read_config(i);
        }
        for (i, value) in addr.iter_mut().enumerate() {
            *value = self.csr.read_address(i);
        }
        let byte = |i: usize| ((cfg[i / 4] >> ((i % 4) * 8)) & 0xff) as u8;
        for i in 0..pmp::ENTRIES {
            let config = byte(i);
            if config & !0x9f != 0 || config & 3 == 2 || addr[i] & !pmp::ADDRESS_MASK != 0 {
                return Err(fail(Error::InvalidState, InstallEffect::NotApplied));
            }
            if let Some((start, end)) = range(config, addr[i], if i == 0 { 0 } else { addr[i - 1] })
            {
                if u128::from(requested.region.base()) < end && start < requested.region.end() {
                    return Err(fail(Error::Overlap, InstallEffect::NotApplied));
                }
            }
        }
        let start = (0..=pmp::ENTRIES - layout.len)
            .find(|&start| {
                (start..start + layout.len)
                    .all(|i| byte(i) == 0 && (i + 1 == pmp::ENTRIES || byte(i + 1) & 0x18 != TOR))
            })
            .ok_or_else(|| fail(Error::Capacity, InstallEffect::NotApplied))?;

        let partial = InstallEffect::PossiblyPartial { observed: None };
        for (i, entry) in layout.entries.iter().take(layout.len).enumerate() {
            let index = start + i;
            let value = entry.addr as u32;
            self.csr.write_address(index, value);
            addr[index] = value;
            let actual = self.csr.read_address(index);
            if actual != value {
                return Err(fail(
                    Error::Readback {
                        register: Register::Address(index),
                        expected: value,
                        actual,
                    },
                    partial,
                ));
            }
        }
        let index = start + layout.len - 1;
        let bank = index / 4;
        let shift = (index % 4) * 8;
        cfg[bank] = (cfg[bank] & !(0xff << shift))
            | (u32::from(layout.entries[layout.len - 1].cfg) << shift);
        self.csr.write_config(bank, cfg[bank]);
        for (i, expected) in cfg.iter().copied().enumerate() {
            let actual = self.csr.read_config(i);
            if actual != expected {
                return Err(fail(
                    Error::Readback {
                        register: Register::Config(i),
                        expected,
                        actual,
                    },
                    partial,
                ));
            }
        }
        for (i, expected) in addr.iter().copied().enumerate() {
            let actual = self.csr.read_address(i);
            if actual != expected {
                return Err(fail(
                    Error::Readback {
                        register: Register::Address(i),
                        expected,
                        actual,
                    },
                    partial,
                ));
            }
        }
        Ok(BackendOutcome::Installed(requested))
    }
}

fn range(cfg: u8, addr: u32, previous: u32) -> Option<(u128, u128)> {
    let limit = 1u128 << pmp::PHYSICAL_ADDRESS_BITS;
    let (start, end) = match cfg & 0x18 {
        0 => return None,
        TOR => (u128::from(previous) << 2, u128::from(addr) << 2),
        NA4 => (u128::from(addr) << 2, (u128::from(addr) << 2) + 4),
        NAPOT => {
            let ones = addr.trailing_ones();
            let size = 1u128 << (ones + 3);
            let start = (u128::from(addr) & !((1u128 << ones) - 1)) << 2;
            (start, (start + size).min(limit))
        }
        _ => unreachable!(),
    };
    (start < end).then_some((start, end))
}

/// Direct Pocket CSR access, available only on RV32.
#[cfg(target_arch = "riscv32")]
pub struct Hardware(());

#[cfg(target_arch = "riscv32")]
impl Hardware {
    /// # Safety
    ///
    /// The caller must exclusively own the PMP CSRs, prevent concurrent modification (including
    /// interrupts), and ensure every intermediate and final locked configuration permits the
    /// executing code, stack, trap handler, and all other required accesses until reset.
    /// The caller must also ensure the target implements Pocket's documented PMP parameters.
    pub unsafe fn new() -> Self {
        Self(())
    }
}

#[cfg(target_arch = "riscv32")]
macro_rules! csr_dispatch {
    ($index:expr, $operation:ident, $value:expr, $($index_literal:literal => $number:literal),+ $(,)?) => {
        match $index {
            $($index_literal => csr_dispatch!(@$operation $number, $value),)+
            _ => panic!("invalid PMP CSR index"),
        }
    };
    (@read $number:literal, $value:expr) => {{
        let value: u32;
        unsafe {
            core::arch::asm!(concat!("csrr {value}, ", stringify!($number)), value = out(reg) value, options(nostack));
        }
        value
    }};
    (@write $number:literal, $value:expr) => {{
        unsafe {
            core::arch::asm!(concat!("csrw ", stringify!($number), ", {value}"), value = in(reg) $value, options(nostack));
        }
    }};
}

#[cfg(target_arch = "riscv32")]
impl CsrAccess for Hardware {
    fn read_config(&mut self, index: usize) -> u32 {
        csr_dispatch!(index, read, (), 0 => 0x3a0, 1 => 0x3a1, 2 => 0x3a2, 3 => 0x3a3)
    }
    fn read_address(&mut self, index: usize) -> u32 {
        csr_dispatch!(index, read, (), 0 => 0x3b0, 1 => 0x3b1, 2 => 0x3b2, 3 => 0x3b3, 4 => 0x3b4, 5 => 0x3b5, 6 => 0x3b6, 7 => 0x3b7, 8 => 0x3b8, 9 => 0x3b9, 10 => 0x3ba, 11 => 0x3bb, 12 => 0x3bc, 13 => 0x3bd, 14 => 0x3be, 15 => 0x3bf)
    }
    fn write_config(&mut self, index: usize, value: u32) {
        csr_dispatch!(index, write, value, 0 => 0x3a0, 1 => 0x3a1, 2 => 0x3a2, 3 => 0x3a3)
    }
    fn write_address(&mut self, index: usize, value: u32) {
        csr_dispatch!(index, write, value, 0 => 0x3b0, 1 => 0x3b1, 2 => 0x3b2, 3 => 0x3b3, 4 => 0x3b4, 5 => 0x3b5, 6 => 0x3b6, 7 => 0x3b7, 8 => 0x3b8, 9 => 0x3b9, 10 => 0x3ba, 11 => 0x3bb, 12 => 0x3bc, 13 => 0x3bd, 14 => 0x3be, 15 => 0x3bf)
    }
}
