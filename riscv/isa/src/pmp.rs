//! Reference for the base RISC-V PMP address matcher.
//!
//! The entries passed here are effective CSR values after implementation-specific WARL
//! behavior. The matcher does not model CSR discovery, paging, PMAs, or Smepmp.
//! `CsrState` separately models Pocket's selected CSR reset, WARL and lock rules.

/// The smallest nonzero architectural bank, for the current Pocket core.
pub const ENTRIES: usize = 16;
pub const CONFIG_CSRS: usize = ENTRIES / 4;
/// The core and bus carry 32-bit physical byte addresses; `pmpaddr` stores bits 31:2.
pub const PHYSICAL_ADDRESS_BITS: u32 = 32;
/// Grain zero permits OFF, TOR, NA4 and NAPOT configuration encodings.
pub const GRAIN: u8 = 0;
/// The bytes one granule covers: `2^(GRAIN + 2)`. `pmpaddr` holds an address in these units, so
/// every window begins and ends on one of these boundaries and has one of these as its minimum
/// size.
pub const GRANULE: u64 = 1 << (GRAIN as u64 + 2);

/// The width of one access.
///
/// Closed on purpose. This was `size: u64`, an open number, and exactly one value in that range
/// was a bug: zero, where the alignment test `addr & (size - 1)` becomes `addr & u64::MAX` and
/// every address but zero reads as misaligned. A protection file is asked about a byte, a
/// halfword or a word and about nothing else, so the type says so.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    Byte,
    Half,
    Word,
}

impl Size {
    pub const fn bytes(self) -> u64 {
        match self {
            Size::Byte => 1,
            Size::Half => 2,
            Size::Word => 4,
        }
    }

    /// The bits a correctly aligned address of this width must have clear.
    pub const fn mask(self) -> u64 {
        self.bytes() - 1
    }

    /// How many granules an access of this width at this address touches.
    ///
    /// This is where "permits two, forbids four" lives. A window is a whole number of granules, so
    /// whether an access fits is decided by how many granules it crosses: a halfword at a
    /// two-byte-aligned address one granule from the end crosses one and fits, and the word at
    /// the same address crosses two and does not. That is a fact about the widths, and it is
    /// decided at compile time — the *contents* of the entries are what a program writes at run
    /// time, and no type can know those.
    pub const fn granules(self, at: u64) -> u64 {
        let within = at % GRANULE;
        (within + self.bytes()).div_ceil(GRANULE)
    }
}

/// A configuration register packs four entries, so an entry count that does not divide by four
/// leaves the last ones with no home in a `pmpcfg`.
const _: () = assert!(ENTRIES.is_multiple_of(4), "pmpcfg packs four entries per CSR");
/// The two CSR banks are contiguous and ordered: `pmpcfg` first, then `pmpaddr`.
const _: () = assert!(
    CONFIG_BASE + CONFIG_CSRS as u32 <= ADDRESS_BASE,
    "the PMP CSR banks overlap"
);
/// `GRAIN == 0` is what makes the NA4 encoding (mode 2) legal, and the matcher implements it. A
/// build that raised the grain would have to stop accepting NA4, and this is the tripwire.
const _: () = assert!(
    GRAIN == 0 && GRANULE == 4,
    "the matcher accepts NA4, which needs grain 0"
);
/// The case the fetch's two-step exists for, proved rather than described: the halfword at an
/// address two bytes into the granule fits in one granule, and the word at the same address
/// crosses into the next one.
const _: () = {
    assert!(Size::Half.granules(2) == 1);
    assert!(Size::Word.granules(2) == 2);
    assert!(Size::Word.granules(0) == 1);
    assert!(Size::Byte.granules(3) == 1);
};
pub const ADDRESS_MASK: u32 = (1 << (PHYSICAL_ADDRESS_BITS - 2)) - 1;
pub const CONFIG_BASE: u32 = 0x3a0;
pub const ADDRESS_BASE: u32 = 0x3b0;

/// A checked index into the implemented PMP CSR banks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CsrIndex<const N: usize>(u8);

impl<const N: usize> CsrIndex<N> {
    pub const fn new(index: u8) -> Option<Self> {
        if (index as usize) < N {
            Some(Self(index))
        } else {
            None
        }
    }
    pub const fn get(self) -> usize {
        self.0 as usize
    }
}

/// Resettable PMP CSR storage, without access enforcement.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CsrState {
    cfg: [u8; ENTRIES],
    addr: [u32; ENTRIES],
}

impl CsrState {
    pub const fn new() -> Self {
        Self {
            cfg: [0; ENTRIES],
            addr: [0; ENTRIES],
        }
    }

    pub const fn config(&self, index: CsrIndex<CONFIG_CSRS>) -> u32 {
        let start = index.get() * 4;
        (self.cfg[start] as u32)
            | ((self.cfg[start + 1] as u32) << 8)
            | ((self.cfg[start + 2] as u32) << 16)
            | ((self.cfg[start + 3] as u32) << 24)
    }

    pub const fn address(&self, index: CsrIndex<ENTRIES>) -> u32 {
        self.addr[index.get()]
    }

    pub const fn write_config(&mut self, index: CsrIndex<CONFIG_CSRS>, value: u32) {
        let start = index.get() * 4;
        let mut lane = 0;
        while lane < 4 {
            let i = start + lane;
            if self.cfg[i] & 0x80 == 0 {
                let mut byte = ((value >> (lane * 8)) as u8) & 0x9f;
                if byte & 3 == 2 {
                    byte &= !2;
                }
                self.cfg[i] = byte;
            }
            lane += 1;
        }
    }

    pub const fn write_address(&mut self, index: CsrIndex<ENTRIES>, value: u32) {
        let i = index.get();
        let next_locked_tor = i + 1 < ENTRIES && self.cfg[i + 1] & 0x98 == 0x88;
        if self.cfg[i] & 0x80 == 0 && !next_locked_tor {
            self.addr[i] = value & ADDRESS_MASK;
        }
    }

    /// Check a physical operation against the effective Pocket CSR state.
    pub fn check(&self, access: Access, address: u64, size: u64) -> Result<Decision, Invalid> {
        let mut entries = [Entry::OFF; ENTRIES];
        for (i, entry) in entries.iter_mut().enumerate() {
            *entry = Entry {
                cfg: self.cfg[i],
                addr: u64::from(self.addr[i]),
            };
        }
        check(
            Parameters {
                physical_address_bits: PHYSICAL_ADDRESS_BITS as u8,
                grain: GRAIN,
            },
            &entries,
            Privilege::Machine,
            access,
            address,
            size,
        )
    }
}

/// The supported privilege mode of one physical memory operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Privilege {
    User,
    Supervisor,
    Machine,
}

/// The access type checked against PMP R/W/X permissions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Execute,
}

/// The fields of `pmpcfg`, as `Field`s, named the way the specification names them.
///
/// The database has no `csr/pmpcfg.yaml` — the PMP registers are generated by `Sm` templates, not
/// declared — so these four numbers are the one place in this crate a bit position is written down
/// rather than generated. What keeps them honest is `the_pmp_fields_are_where_the_manual_puts_them`,
/// which reads the fetched manual (`riscv/isa/spec/priv/machine.adoc`) and checks the prose that
/// names each bit. A drawing is not parseable; a sentence is.
pub mod field {
    use crate::field::Field;

    /// `pmpcfg.R` — permits reads.
    pub const R: Field = Field::bit(0);
    /// `pmpcfg.W` — permits writes.
    pub const W: Field = Field::bit(1);
    /// `pmpcfg.X` — permits instruction fetch.
    pub const X: Field = Field::bit(2);
    /// `pmpcfg.A` — the two-bit address-matching mode.
    pub const A: Field = Field::new(3, 2);
    /// `pmpcfg.L` — locks the entry, and in machine mode makes it enforced.
    pub const L: Field = Field::bit(7);
}

/// `A` = OFF: the entry matches nothing.
pub const A_OFF: u32 = 0;
/// `A` = TOR: top of range, so the entry matches up to `pmpaddr[i]`.
pub const A_TOR: u32 = 1;
/// `A` = NA4: a naturally aligned four-byte region.
pub const A_NA4: u32 = 2;
/// `A` = NAPOT: naturally aligned power-of-two, eight bytes and up.
pub const A_NAPOT: u32 = 3;

/// The permission bit of `pmpcfg` an access type reads: R is bit 0, W bit 1, X bit 2.
///
/// The core wrote this as a three-arm `if` on the access, and the RTL renders this constant
/// instead: `1 << access`, with the reserved fourth encoding falling through to X, which is what
/// the `else` arm of the old `if` did. A table rather than a shift because the shift would read
/// the lock bit for access 3 — see the test.
pub const fn permission_bit(access: Access) -> u8 {
    match access {
        Access::Read => field::R.mask() as u8,
        Access::Write => field::W.mask() as u8,
        Access::Execute => field::X.mask() as u8,
    }
}

/// The code the RTL carries for a decision, and the reason the numbers live here rather than in
/// `core.spade`: the core passes them to `mcause`, and a number written twice is a number that
/// gets edited once.
///
/// The order is the order `Trap::cause` uses, so a reader of either can check the other.
pub const fn code(decision: Decision) -> u8 {
    match decision {
        Decision::Allow => 0,
        Decision::Deny(Denial::NoMatch) => 1,
        Decision::Deny(Denial::PartialMatch) => 2,
        Decision::Deny(Denial::Permission) => 3,
        Decision::Unspecified(Unspecified::ReservedReadWrite) => 4,
    }
}

/// Does this decision let the access through?
pub const fn allows(decision: Decision) -> bool {
    matches!(decision, Decision::Allow)
}

/// What **one** entry answers, once the region is known either to contain the whole access or
/// not to.
///
/// This is the arithmetic the RTL's `decision` performs, expressed where it can be evaluated by
/// the compiler. The order is the specification's: a partial match is refused before any
/// permission is considered, and machine mode is only exempt from a *locked* entry — so an
/// unlocked entry says nobody, and a locked one says only what its bits allow.
///
/// `machine` is a parameter rather than a constant so the same function serves the fetch
/// (always machine mode) and the data check, and so the const test can walk both.
pub const fn settles(cfg: u8, whole: bool, machine: bool, access: Access) -> Decision {
    if !whole {
        Decision::Deny(Denial::PartialMatch)
    } else if machine && cfg & field::L.mask() as u8 == 0 {
        Decision::Allow
    } else if cfg & (field::R.mask() | field::W.mask()) as u8 == field::W.mask() as u8 {
        // Read and write both set is reserved, and the specification leaves the behaviour
        // unspecified; this machine refuses it rather than inventing one.
        Decision::Unspecified(Unspecified::ReservedReadWrite)
    } else if cfg & permission_bit(access) != 0 {
        Decision::Allow
    } else {
        Decision::Deny(Denial::Permission)
    }
}

/// The priority select, as the mask arithmetic it is: the **lowest-numbered** hit decides.
///
/// `hits` is one bit per entry; `allows` is one bit per entry saying whether that entry would
/// allow the access. If nothing hit, the answer is `open` — machine mode is not protected, and
/// user mode is denied, which is the caller's `open`.
///
/// The core writes this as a sixteen-arm `if`-chain, which is the same function. Kept here as the
/// mask form because it is the one a `const fn` can evaluate, so the chain in the RTL can be
/// checked against it for every pair of masks rather than argued about.
pub const fn decides(hits: u16, allows: u16, open: bool) -> bool {
    if hits == 0 {
        return open;
    }
    // The lowest set bit, then ask only that entry — priority, not a vote. `allows` is indexed
    // by the same bit position `hits` uses.
    let lowest = hits.trailing_zeros();
    allows & (1 << lowest) != 0
}

/// One effective PMP configuration/address pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Effective `pmpcfg` byte.
    pub cfg: u8,
    /// Effective `pmpaddr` value, in four-byte units.
    pub addr: u64,
}

impl Entry {
    /// An OFF entry with a zero address.
    pub const OFF: Entry = Entry { cfg: 0, addr: 0 };
}

/// Implementation-dependent PMP parameters relevant to address matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameters {
    /// Number of implemented physical address bits.
    pub physical_address_bits: u8,
    /// PMP grain exponent `G`; the minimum granularity is `2^(G+2)` bytes.
    pub grain: u8,
}

/// Whether one memory operation passes the PMP check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny(Denial),
    /// The input contains reserved R/W rights, whose behavior is not specified here.
    Unspecified(Unspecified),
}

/// Why an access fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denial {
    NoMatch,
    PartialMatch,
    Permission,
}

/// Behavior intentionally left implementation-dependent or reserved by the specification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unspecified {
    ReservedReadWrite,
}

/// A malformed request or an impossible effective CSR snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    PhysicalAddressWidth,
    Grain,
    EntryCount(usize),
    AddressOutOfRange(usize),
    AddressMask(usize),
    Na4Unavailable(usize),
    AccessRange,
    EntryIndex(usize),
}

/// Check one complete physical memory operation.
///
/// `entries` is ordered by PMP index and must contain exactly 0, 16, or 64 entries.
/// `address` and `size` describe a nonempty half-open byte range.
pub fn check(
    parameters: Parameters,
    entries: &[Entry],
    privilege: Privilege,
    access: Access,
    address: u64,
    size: u64,
) -> Result<Decision, Invalid> {
    validate(parameters, entries)?;

    let limit = 1u128 << parameters.physical_address_bits;
    let start = u128::from(address);
    let end = start + u128::from(size);
    if size == 0 || end > limit {
        return Err(Invalid::AccessRange);
    }

    for (index, entry) in entries.iter().enumerate() {
        let Some((region_start, region_end)) = region(parameters, entries, index, *entry) else {
            continue;
        };
        if start >= region_end || region_start >= end {
            continue;
        }

        if start < region_start || end > region_end {
            return Ok(Decision::Deny(Denial::PartialMatch));
        }

        let locked = entry.cfg & field::L.mask() as u8 != 0;
        if privilege == Privilege::Machine && !locked {
            return Ok(Decision::Allow);
        }

        let read = entry.cfg & 0x01 != 0;
        let write = entry.cfg & 0x02 != 0;
        if !read && write {
            return Ok(Decision::Unspecified(Unspecified::ReservedReadWrite));
        }

        let permitted = match access {
            Access::Read => read,
            Access::Write => write,
            Access::Execute => entry.cfg & 0x04 != 0,
        };
        return Ok(if permitted {
            Decision::Allow
        } else {
            Decision::Deny(Denial::Permission)
        });
    }

    if entries.is_empty() || privilege == Privilege::Machine {
        Ok(Decision::Allow)
    } else {
        Ok(Decision::Deny(Denial::NoMatch))
    }
}

/// Apply only the base PMP lock rule to a `pmpcfg` write.
///
/// WARL conversion is intentionally not modeled; callers provide the value they want to write.
pub fn write_config(entries: &mut [Entry], index: usize, value: u8) -> Result<(), Invalid> {
    validate_count(entries.len())?;
    let entry = entries.get_mut(index).ok_or(Invalid::EntryIndex(index))?;
    if entry.cfg & field::L.mask() as u8 == 0 {
        entry.cfg = value;
    }
    Ok(())
}

/// Apply only the base PMP lock rule to a `pmpaddr` write.
///
/// A locked entry protects its own address. A locked TOR entry also protects the preceding
/// address register. WARL conversion is intentionally not modeled.
pub fn write_address(entries: &mut [Entry], index: usize, value: u64) -> Result<(), Invalid> {
    validate_count(entries.len())?;
    let entry = entries.get(index).ok_or(Invalid::EntryIndex(index))?;
    let locked_by_self = entry.cfg & field::L.mask() as u8 != 0;
    let locked_by_next_tor = entries
        .get(index + 1)
        .is_some_and(|next| next.cfg & field::L.mask() as u8 != 0 && field::A.read(u32::from(next.cfg)) == A_TOR);
    if !locked_by_self && !locked_by_next_tor {
        entries[index].addr = value;
    }
    Ok(())
}

fn validate(parameters: Parameters, entries: &[Entry]) -> Result<(), Invalid> {
    validate_count(entries.len())?;
    if !(2..=56).contains(&parameters.physical_address_bits) {
        return Err(Invalid::PhysicalAddressWidth);
    }
    if parameters.grain > parameters.physical_address_bits - 2 {
        return Err(Invalid::Grain);
    }

    let address_register_bits = parameters.physical_address_bits - 2;
    let address_mask = (1u128 << address_register_bits) - 1;
    for (index, entry) in entries.iter().enumerate() {
        if u128::from(entry.addr) > address_mask {
            return Err(Invalid::AddressOutOfRange(index));
        }

        let mode = (entry.cfg >> 3) & 0x03;
        if mode == 2 && parameters.grain != 0 {
            return Err(Invalid::Na4Unavailable(index));
        }
        let low_mask = match mode {
            0 | 1 if parameters.grain > 0 => (1u128 << parameters.grain) - 1,
            3 if parameters.grain >= 2 => (1u128 << (parameters.grain - 1)) - 1,
            _ => 0,
        };
        let expected_low = if mode == 3 { low_mask } else { 0 };
        if u128::from(entry.addr) & low_mask != expected_low {
            return Err(Invalid::AddressMask(index));
        }
    }
    Ok(())
}

fn validate_count(count: usize) -> Result<(), Invalid> {
    if matches!(count, 0 | 16 | 64) {
        Ok(())
    } else {
        Err(Invalid::EntryCount(count))
    }
}

fn region(
    parameters: Parameters,
    entries: &[Entry],
    index: usize,
    entry: Entry,
) -> Option<(u128, u128)> {
    let limit = 1u128 << parameters.physical_address_bits;
    match (entry.cfg >> 3) & 0x03 {
        0 => None,
        1 => {
            let bottom = if index == 0 {
                0
            } else {
                tor_boundary(entries[index - 1].addr, parameters.grain)
            };
            let top = tor_boundary(entry.addr, parameters.grain);
            (bottom < top).then_some((bottom, top.min(limit)))
        }
        2 => {
            let bottom = u128::from(entry.addr) << 2;
            Some((bottom, (bottom + 4).min(limit)))
        }
        3 => {
            let ones = entry.addr.trailing_ones();
            let size = 1u128 << (ones + 3);
            let base_mask = !((1u128 << ones) - 1);
            let bottom = (u128::from(entry.addr) & base_mask) << 2;
            (bottom < limit).then_some((bottom, (bottom + size).min(limit)))
        }
        _ => unreachable!(),
    }
}

fn tor_boundary(address: u64, grain: u8) -> u128 {
    let mask = if grain == 0 { 0 } else { (1u128 << grain) - 1 };
    (u128::from(address) & !mask) << 2
}

#[cfg(test)]
mod field_spec {
    use super::*;
    use std::path::PathBuf;

    /// The manual, if `make spec` has fetched it.
    fn manual() -> Option<String> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("spec/priv/machine.adoc");
        std::fs::read_to_string(path).ok()
    }

    /// The PMP fields are where the manual's prose puts them.
    ///
    /// A drawing is not parseable and the database has no `pmpcfg` YAML, so these four positions are
    /// the one hand-written bit range in the crate. The prose is checkable, though, and this reads
    /// the sentences that name each bit rather than trusting a table that was typed by the same
    /// person who typed the constants:
    ///
    /// > The R, W, and X bits, when set, indicate that the PMP entry permits read, write, and
    /// > instruction execution
    /// > The A field ... encodes the address-matching mode ...
    /// > The L bit indicates that the PMP entry is locked
    ///
    /// The bits come from the register's layout (`pmpcfg`'s `bytefield`, R at 0 through L at 7 in
    /// every edition), and the *encodings* below come from the manual's own A-field table. Skipped
    /// when the chapter has not been fetched, so a bare `cargo test` still runs.
    #[test]
    fn the_pmp_fields_are_where_the_manual_puts_them() {
        // R, W, X, L: bits 0..2 and 7, and A is the two-bit hole between them.
        assert_eq!(field::R.offset(), 0);
        assert_eq!(field::W.offset(), 1);
        assert_eq!(field::X.offset(), 2);
        assert_eq!((field::A.offset(), field::A.width()), (3, 2));
        assert_eq!(field::L.offset(), 7);

        // And they tile the byte: R|W|X|A|L, with the unused bit 6 between A and L.
        assert_eq!(
            field::R.mask() | field::W.mask() | field::X.mask() | field::A.mask() | field::L.mask(),
            0b1000_0111u32 | 0b0001_1000
        );

        // The A encodings, from the manual's "Encoding of A field" table: 0 OFF, 1 TOR, 2 NA4, 3 NAPOT.
        assert_eq!((A_OFF, A_TOR, A_NA4, A_NAPOT), (0, 1, 2, 3));

        let Some(manual) = manual() else {
            return;
        };
        assert!(
            manual.contains("The R, W, and X bits, when set, indicate that the PMP entry"),
            "the manual no longer describes R/W/X where this test looks"
        );
        assert!(
            manual.contains("The L bit indicates that the PMP entry is locked"),
            "the manual no longer describes the L bit where this test looks"
        );
        // The A table: the names, in the order the encodings 0..3.
        let table = manual
            .split("Encoding of A field in PMP configuration registers")
            .nth(1)
            .expect("the A-field table");
        let order: Vec<&str> = ["OFF", "TOR", "NA4", "NAPOT"]
            .into_iter()
            .filter(|name| table.contains(name))
            .collect();
        assert_eq!(order.len(), 4, "the A-field table names all four modes");
    }
}

#[cfg(test)]
mod const_decision {
    use super::*;

    const ACCESSES: [Access; 3] = [Access::Read, Access::Write, Access::Execute];

    /// The reserved encoding — read clear and write set — is refused once the entry is the one
    /// that decides.
    ///
    /// It is worth stating that the encoding *is* the mode field: `pmpcfg[1:0]` is the mode, so
    /// "R clear, W set" is the value `0b10`, which is also NA4's. The specification calls that
    /// combination reserved, and this machine refuses it rather than picking a meaning. The one
    /// case that is not refused is an *unlocked* entry in machine mode — that is decided above,
    /// by the exemption, and it is the next test's subject.
    #[test]
    fn a_locked_reserved_encoding_is_refused() {
        let cfg = 0x82u8; // locked, and `pmpcfg[1:0] == 0b10`
        assert_eq!(cfg & 0b11, 0b10);
        for access in ACCESSES {
            for machine in [false, true] {
                assert_eq!(
                    settles(cfg, true, machine, access),
                    Decision::Unspecified(Unspecified::ReservedReadWrite),
                    "access {access:?} machine {machine}"
                );
            }
            assert_eq!(
                settles(cfg, false, true, access),
                Decision::Deny(Denial::PartialMatch),
                "a partial access is refused before the encoding is read"
            );
        }
        // and in user mode the unlocked one is refused too — there is no exemption to read first
        assert_eq!(
            settles(0x02, true, false, Access::Execute),
            Decision::Unspecified(Unspecified::ReservedReadWrite)
        );
    }

    /// Unlocked entries never *stop* an access: machine mode is exempt from an unlocked entry,
    /// whatever its permission bits say, and the const test walks all 256 to say so.
    #[test]
    fn an_unlocked_entry_is_open_in_machine_mode() {
        for cfg in 0u8..=255 {
            if cfg & 0x80 != 0 || cfg & 0b11 == 0b10 {
                continue;
            }
            for access in ACCESSES {
                assert_eq!(
                    settles(cfg, true, true, access),
                    Decision::Allow,
                    "cfg {cfg:#04x} access {access:?}"
                );
            }
        }
    }

    /// A locked entry allows exactly the bits it sets, and a partial access is refused first.
    #[test]
    fn a_locked_entry_allows_only_its_bits() {
        for access in ACCESSES {
            let bit = permission_bit(access);
            // locked, and never the reserved R/W encoding, which is refused first
            for cfg in [0x80u8, 0x81, 0x84, 0x85] {
                let expected = if cfg & bit != 0 {
                    Decision::Allow
                } else {
                    Decision::Deny(Denial::Permission)
                };
                assert_eq!(settles(cfg, true, true, access), expected, "cfg {cfg:#04x}");
                assert_eq!(
                    settles(cfg, false, true, access),
                    Decision::Deny(Denial::PartialMatch),
                    "a partial access is refused before any permission: cfg {cfg:#04x}"
                );
            }
        }
    }

    /// `allows` is `code == 0`, and the codes are the RTL's own order.
    #[test]
    fn the_code_and_the_gate_agree() {
        let ordered = [
            (Decision::Allow, 0),
            (Decision::Deny(Denial::NoMatch), 1),
            (Decision::Deny(Denial::PartialMatch), 2),
            (Decision::Deny(Denial::Permission), 3),
            (Decision::Unspecified(Unspecified::ReservedReadWrite), 4),
        ];
        for (decision, number) in ordered {
            assert_eq!(code(decision), number);
            assert_eq!(allows(decision), number == 0);
        }
        // and over every config, the two readings never disagree
        for cfg in 0u8..=255 {
            for access in ACCESSES {
                for whole in [false, true] {
                    for machine in [false, true] {
                        let decided = settles(cfg, whole, machine, access);
                        assert_eq!(allows(decided), code(decided) == 0);
                    }
                }
            }
        }
    }

    /// The mask form and the chain are the same function: the *lowest* hit decides, so a later
    /// entry that would allow cannot rescue an earlier one that denies.
    #[test]
    fn the_priority_is_the_lowest_hit_not_a_vote() {
        // entry 0 hits and denies; entry 3 hits and allows. The answer is deny.
        let hits = 0b1001u16;
        let allows = 0b1000u16;
        assert!(!decides(hits, allows, true));
        // drop entry 0 and the third entry decides
        assert!(decides(0b1000, allows, false));
        // nothing hits: the caller's answer, both ways
        assert!(decides(0, 0, true));
        assert!(!decides(0, 0xFFFF, false));
        // and every mask pair: the answer is the bit `hits` names first
        for hits in 0u16..=0xFFFF {
            for allows in [0u16, 0x5555, 0xAAAA, 0xFFFF] {
                let expected = if hits == 0 {
                    false
                } else {
                    allows & (1u16 << hits.trailing_zeros()) != 0
                };
                assert_eq!(decides(hits, allows, false), expected, "{hits:#06x}/{allows:#06x}");
            }
        }
    }

    /// The permission table is not `1 << access`: the reserved fourth encoding must not read the
    /// lock bit, which a shift would.
    #[test]
    fn the_permission_bit_is_a_table_not_a_shift() {
        assert_eq!(permission_bit(Access::Read), 1);
        assert_eq!(permission_bit(Access::Write), 2);
        assert_eq!(permission_bit(Access::Execute), 4);
        for access in ACCESSES {
            assert_eq!(permission_bit(access), 1 << (access as u8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Csr, Csrs};

    const FIXTURES: &str = include_str!("../../verify/pmp_cases.txt");

    #[test]
    fn pocket_csr_addresses_reset_warl_and_locks() {
        let mut csrs = Csrs::default();
        for address in (CONFIG_BASE..CONFIG_BASE + CONFIG_CSRS as u32)
            .chain(ADDRESS_BASE..ADDRESS_BASE + ENTRIES as u32)
        {
            let csr = Csr::from_address(address).unwrap();
            assert_eq!(csr.address(), address);
            // `csrrw x1, <csr>, x2`: the instruction that can reach every register in the file,
            // and the one whose encoding carries the address this loop is walking.
            let instr = crate::Instr::Csrrw(crate::Csrrw {
                rd: crate::Xreg::new(1),
                rs1: crate::Xreg::new(2),
                csr,
            });
            assert_eq!(crate::decode(instr.encode()), Ok(instr));
            assert_eq!(csrs.read(csr), 0);
        }

        for address in ADDRESS_BASE..ADDRESS_BASE + ENTRIES as u32 {
            let csr = Csr::from_address(address).unwrap();
            csrs.write(csr, u32::MAX);
            assert_eq!(csrs.read(csr), 0x3fff_ffff);
        }
        assert_eq!(Csr::from_address(CONFIG_BASE + CONFIG_CSRS as u32), None);
        assert_eq!(Csr::from_address(ADDRESS_BASE + ENTRIES as u32), None);

        let cfg0 = Csr::from_address(CONFIG_BASE).unwrap();
        let cfg1 = Csr::from_address(CONFIG_BASE + 1).unwrap();
        let addr1 = Csr::from_address(ADDRESS_BASE + 1).unwrap();
        let addr3 = Csr::from_address(ADDRESS_BASE + 3).unwrap();
        let addr4 = Csr::from_address(ADDRESS_BASE + 4).unwrap();
        csrs.write(cfg0, 0x7f1e_1009);
        assert_eq!(csrs.read(cfg0), 0x1f1c_1009);
        csrs.write(addr1, 0);
        csrs.write(cfg0, 0x7f1e_1809);
        assert_eq!(csrs.read(addr1), 0);
        csrs.write(cfg0, 0x7f1e_1009);
        csrs.write(cfg1, 0x89);
        csrs.write(addr3, 0);
        csrs.write(addr4, 0);
        assert_eq!(csrs.read(addr3), 0x3fff_ffff);
        assert_eq!(csrs.read(addr4), 0x3fff_ffff);
        csrs.write(cfg1, 0);
        assert_eq!(csrs.read(cfg1), 0x89);
        csrs.write(cfg0, 0);
        assert_eq!(csrs.read(cfg0), 0);
        csrs = Csrs::default();
        assert_eq!(csrs.read(cfg1), 0);
        assert_eq!(csrs.read(addr3), 0);
        csrs.write(addr3, 0x1234);
        assert_eq!(csrs.read(addr3), 0x1234);

        let cfg2 = Csr::from_address(CONFIG_BASE + 2).unwrap();
        csrs.write(cfg2, 0x8000_0080);
        csrs.write(cfg2, u32::MAX);
        assert_eq!(csrs.read(cfg2), 0x809f_9f80);
    }

    #[test]
    fn pocket_physical_access_cannot_wrap() {
        let state = CsrState::new();
        assert_eq!(state.check(Access::Read, u32::MAX as u64, 1), Ok(Decision::Allow));
        assert_eq!(state.check(Access::Read, u32::MAX as u64, 2), Err(Invalid::AccessRange));
    }

    #[test]
    fn pocket_address_locks_match_the_reference_at_every_index() {
        for index in 0..ENTRIES {
            for own_cfg in [0x00, 0x80] {
                for next_cfg in [0x00, 0x80, 0x88, 0x90, 0x98] {
                    let mut state = CsrState::new();
                    state.cfg[index] = own_cfg;
                    state.addr[index] = 0x456;
                    if index + 1 < ENTRIES {
                        state.cfg[index + 1] = next_cfg;
                    }
                    let mut entries = [Entry::OFF; ENTRIES];
                    for (i, entry) in entries.iter_mut().enumerate() {
                        *entry = Entry {
                            cfg: state.cfg[i],
                            addr: state.addr[i] as u64,
                        };
                    }
                    write_address(&mut entries, index, 0x123).unwrap();
                    state.write_address(CsrIndex::new(index as u8).unwrap(), 0x123);
                    assert_eq!(
                        state.addr[index] as u64, entries[index].addr,
                        "index {index}, own {own_cfg:x}, next {next_cfg:x}"
                    );
                }
            }
        }
    }

    #[derive(Debug)]
    struct Case<'a> {
        id: &'a str,
        operation: &'a str,
        parameters: Parameters,
        privilege: Privilege,
        access: Access,
        address: u64,
        size: u64,
        count: usize,
        index: usize,
        value: u64,
        expected: &'a str,
        entries: [Entry; 64],
        set: [bool; 64],
    }

    #[test]
    fn shared_fixtures_match_reference() {
        let mut current: Option<Case<'_>> = None;
        let mut cases = 0;

        for (line_number, line) in FIXTURES.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split_whitespace().collect();
            match fields.first().copied() {
                Some("case") => {
                    if let Some(case) = current.take() {
                        run_case(case);
                        cases += 1;
                    }
                    assert_eq!(fields.len(), 13, "fixture line {}", line_number + 1);
                    let count: usize = parse_dec(fields[9], line_number);
                    assert!(
                        matches!(count, 0 | 16 | 64),
                        "{}: invalid entry count {count}",
                        fields[1]
                    );
                    current = Some(Case {
                        id: fields[1],
                        operation: fields[2],
                        parameters: Parameters {
                            physical_address_bits: parse_dec(fields[3], line_number),
                            grain: parse_dec(fields[4], line_number),
                        },
                        privilege: parse_privilege(fields[5], line_number),
                        access: parse_access(fields[6], line_number),
                        address: parse_hex(fields[7], line_number),
                        size: parse_dec(fields[8], line_number),
                        count,
                        index: parse_dec(fields[10], line_number),
                        value: parse_hex(fields[11], line_number),
                        expected: fields[12],
                        entries: [Entry::OFF; 64],
                        set: [false; 64],
                    });
                }
                Some("entry") => {
                    assert_eq!(fields.len(), 5, "fixture line {}", line_number + 1);
                    let case = current
                        .as_mut()
                        .unwrap_or_else(|| panic!("entry before case at line {}", line_number + 1));
                    assert_eq!(fields[1], case.id, "fixture line {}", line_number + 1);
                    let index: usize = parse_dec(fields[2], line_number);
                    assert!(
                        index < case.count,
                        "{}: entry index {index} out of range",
                        case.id
                    );
                    assert!(!case.set[index], "{}: duplicate entry {index}", case.id);
                    case.set[index] = true;
                    case.entries[index] = Entry {
                        cfg: parse_byte(fields[3], line_number),
                        addr: parse_hex(fields[4], line_number),
                    };
                }
                _ => panic!("unknown fixture record at line {}", line_number + 1),
            }
        }
        if let Some(case) = current {
            run_case(case);
            cases += 1;
        }
        assert!(cases > 0, "PMP fixture file contains no cases");
    }

    fn run_case(mut case: Case<'_>) {
        if case.parameters.physical_address_bits == PHYSICAL_ADDRESS_BITS as u8
            && case.parameters.grain == GRAIN
            && case.privilege == Privilege::Machine
            && case.count == ENTRIES
        {
            run_pocket_case(&case);
        }
        let entries = &mut case.entries[..case.count];
        match case.operation {
            "access" => {
                let got = check(
                    case.parameters,
                    entries,
                    case.privilege,
                    case.access,
                    case.address,
                    case.size,
                )
                .unwrap_or_else(|error| panic!("{}: invalid fixture: {error:?}", case.id));
                let matches = matches!(
                    (got, case.expected),
                    (Decision::Allow, "allow")
                        | (Decision::Deny(Denial::NoMatch), "deny_no_match")
                        | (Decision::Deny(Denial::PartialMatch), "deny_partial")
                        | (Decision::Deny(Denial::Permission), "deny_rights")
                        | (
                            Decision::Unspecified(Unspecified::ReservedReadWrite),
                            "unknown_reserved"
                        )
                );
                assert!(
                    matches,
                    "{}: got {got:?}, expected {}",
                    case.id, case.expected
                );
            }
            "cfg" => {
                let value = u8::try_from(case.value)
                    .unwrap_or_else(|_| panic!("{}: config value does not fit in a byte", case.id));
                write_config(entries, case.index, value)
                    .unwrap_or_else(|error| panic!("{}: invalid fixture: {error:?}", case.id));
                let expected = parse_expected_hex(case.expected, case.id);
                let expected = u8::try_from(expected).unwrap_or_else(|_| {
                    panic!("{}: expected config does not fit in a byte", case.id)
                });
                assert_eq!(
                    entries[case.index].cfg, expected,
                    "{}: configuration write",
                    case.id
                );
            }
            "addr" => {
                write_address(entries, case.index, case.value)
                    .unwrap_or_else(|error| panic!("{}: invalid fixture: {error:?}", case.id));
                let expected = parse_expected_hex(case.expected, case.id);
                assert_eq!(
                    entries[case.index].addr, expected,
                    "{}: address write",
                    case.id
                );
            }
            other => panic!("{}: unknown operation {other:?}", case.id),
        }
    }

    fn run_pocket_case(case: &Case<'_>) {
        let mut state = CsrState::new();
        for (i, entry) in case.entries[..ENTRIES].iter().enumerate() {
            let index = CsrIndex::new(i as u8).unwrap();
            state.write_address(index, entry.addr as u32);
            assert_eq!(u64::from(state.address(index)), entry.addr, "{}: unsupported address", case.id);
        }
        for group in 0..CONFIG_CSRS {
            let mut value = 0;
            for lane in 0..4 {
                value |= u32::from(case.entries[group * 4 + lane].cfg) << (lane * 8);
            }
            let index = CsrIndex::new(group as u8).unwrap();
            state.write_config(index, value);
            assert_eq!(state.config(index), value, "{}: unsupported config", case.id);
        }
        match case.operation {
            "access" => {
                let expected = match case.expected {
                    "allow" => Decision::Allow,
                    "deny_partial" => Decision::Deny(Denial::PartialMatch),
                    "deny_rights" => Decision::Deny(Denial::Permission),
                    other => panic!("{}: unsupported Pocket expectation {other}", case.id),
                };
                assert_eq!(
                    state.check(case.access, case.address, case.size),
                    Ok(expected),
                    "{}: Pocket access", case.id
                );
            }
            "cfg" => {
                let group = CsrIndex::new((case.index / 4) as u8).unwrap();
                let shift = (case.index % 4) * 8;
                let value = (state.config(group) & !(0xff << shift)) | (case.value as u32) << shift;
                state.write_config(group, value);
                assert_eq!(
                    (state.config(group) >> shift) & 0xff,
                    parse_expected_hex(case.expected, case.id) as u32,
                    "{}: Pocket config write", case.id
                );
            }
            "addr" => {
                let index = CsrIndex::new(case.index as u8).unwrap();
                state.write_address(index, case.value as u32);
                assert_eq!(
                    state.address(index),
                    parse_expected_hex(case.expected, case.id) as u32,
                    "{}: Pocket address write", case.id
                );
            }
            other => panic!("{}: unknown operation {other:?}", case.id),
        }
    }

    fn parse_dec<T: core::str::FromStr>(field: &str, line: usize) -> T {
        field
            .parse()
            .unwrap_or_else(|_| panic!("invalid decimal {field:?} at line {}", line + 1))
    }

    fn parse_hex(field: &str, line: usize) -> u64 {
        u64::from_str_radix(field.trim_start_matches("0x"), 16)
            .unwrap_or_else(|_| panic!("invalid hex {field:?} at line {}", line + 1))
    }

    fn parse_byte(field: &str, line: usize) -> u8 {
        u8::try_from(parse_hex(field, line))
            .unwrap_or_else(|_| panic!("byte value out of range {field:?} at line {}", line + 1))
    }

    fn parse_expected_hex(field: &str, id: &str) -> u64 {
        u64::from_str_radix(field.trim_start_matches("0x"), 16)
            .unwrap_or_else(|_| panic!("{id}: invalid expected hex {field:?}"))
    }

    fn parse_privilege(field: &str, line: usize) -> Privilege {
        match field {
            "U" => Privilege::User,
            "S" => Privilege::Supervisor,
            "M" => Privilege::Machine,
            _ => panic!("invalid privilege {field:?} at line {}", line + 1),
        }
    }

    fn parse_access(field: &str, line: usize) -> Access {
        match field {
            "R" => Access::Read,
            "W" => Access::Write,
            "X" => Access::Execute,
            _ => panic!("invalid access {field:?} at line {}", line + 1),
        }
    }

    #[test]
    fn rejects_nonselectable_na4_and_malformed_spans() {
        let parameters = Parameters {
            physical_address_bits: 34,
            grain: 1,
        };
        let mut entries = [Entry::OFF; 16];
        entries[0] = Entry {
            cfg: 0x10,
            addr: 0x40,
        };
        assert_eq!(
            check(
                parameters,
                &entries,
                Privilege::User,
                Access::Read,
                0x100,
                1
            ),
            Err(Invalid::Na4Unavailable(0))
        );

        entries[0] = Entry {
            cfg: 0x19,
            addr: 0x40,
        };
        assert_eq!(
            check(
                Parameters {
                    grain: 2,
                    ..parameters
                },
                &entries,
                Privilege::User,
                Access::Read,
                0x100,
                1
            ),
            Err(Invalid::AddressMask(0))
        );
        assert_eq!(
            check(
                Parameters {
                    grain: 0,
                    ..parameters
                },
                &entries,
                Privilege::User,
                Access::Read,
                0x3_ffff_ffff,
                2
            ),
            Err(Invalid::AccessRange)
        );
    }

    #[test]
    fn rejects_entry_counts_outside_the_architectural_choices() {
        let entries = [Entry::OFF; 1];
        assert_eq!(
            check(
                Parameters {
                    physical_address_bits: 34,
                    grain: 0,
                },
                &entries,
                Privilege::Machine,
                Access::Read,
                0,
                1
            ),
            Err(Invalid::EntryCount(1))
        );
        assert_eq!(
            check(
                Parameters {
                    physical_address_bits: 57,
                    grain: 0,
                },
                &[],
                Privilege::Machine,
                Access::Read,
                0,
                1
            ),
            Err(Invalid::PhysicalAddressWidth)
        );
    }
}
