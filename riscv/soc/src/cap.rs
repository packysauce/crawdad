//! The capability vocabulary: marker types, the consts they carry, and the table they build.
//!
//! Every surface has the same shape — a marker type, facts as associated consts, and a `const`
//! constructor that fills them. A device declares its register map as a struct (`#[device]`), a
//! board names the window it occupies (`At<BASE, SIZE>`), and the machine's `init` threads the
//! table through the device inits. Nothing an author writes is a free-standing constant.

use crate::machine::{Addr, Kind, Region, Register};
use crate::validate::str_eq;

/// A kind of device. Its identity is a type, so a region can name it without a string.
pub trait Capability: 'static {
    /// The durable key the table stores (`"console"`).
    const KEY: &'static str;
    /// What a diagnostic prints (`"Console"`).
    const NAME: &'static str;
    /// The bus kind the device answers on.
    const KIND: Kind;
    /// The prose the docs page shows for the region.
    const DOC: &'static str = "";
    /// The Spade module that answers, when one exists.
    const DEVICE: Option<&'static str> = None;
}

/// The data half of a capability, so a row can carry it by value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapabilityInfo {
    pub key: &'static str,
    pub name: &'static str,
}

/// Where a device lives: a base and a size, as a type.
pub trait Window {
    const BASE: Addr;
    const SIZE: u32;
}

/// The const constructor for a window: `At<0x8004_0000, 4096>`.
pub struct At<const BASE: u64, const SIZE: u32>;

impl<const BASE: u64, const SIZE: u32> Window for At<BASE, SIZE> {
    const BASE: Addr = Addr(BASE);
    const SIZE: u32 = SIZE;
}

/// A register's name, as a const on the device that declares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegisterName(pub &'static str);

impl RegisterName {
    pub const fn new(name: &'static str) -> Self {
        RegisterName(name)
    }
}

/// Regions one machine may declare.
pub const CAP: usize = 16;

/// What a machine's `init` fills.
pub struct Table {
    regions: [Region; CAP],
    n: usize,
}

impl Table {
    pub const fn new() -> Self {
        Table {
            regions: [Region::EMPTY; CAP],
            n: 0,
        }
    }

    /// Register one instance of capability `T` in the window the board gave it.
    pub const fn region<T: Capability>(
        &mut self,
        base: Addr,
        size: u32,
        registers: &'static [Register],
    ) -> &mut Region {
        assert!(self.n < CAP, "the machine table is full");
        let slot = &mut self.regions[self.n];
        slot.capability = CapabilityInfo {
            key: T::KEY,
            name: T::NAME,
        };
        slot.kind = T::KIND;
        slot.base = base;
        slot.size = size;
        slot.registers = registers;
        slot.doc = if T::DOC.is_empty() { T::NAME } else { T::DOC };
        slot.device = T::DEVICE;
        self.n += 1;
        slot
    }

    /// Assign each row its rank among same-capability rows by ascending base. Called once, after
    /// the machine's `init`.
    pub const fn finish(mut self) -> Self {
        let mut i = 0;
        while i < self.n {
            let key = self.regions[i].capability.key;
            let mut rank = 0;
            let mut j = 0;
            while j < self.n {
                if j != i && str_eq(self.regions[j].capability.key, key) {
                    let a = self.regions[j].base.get();
                    let b = self.regions[i].base.get();
                    if a < b || (a == b && j < i) {
                        rank += 1;
                    }
                }
                j += 1;
            }
            self.regions[i].index = rank as u16;
            i += 1;
        }
        self
    }

    /// The rows, in declaration order.
    pub const fn regions(&self) -> &[Region] {
        let (head, _) = self.regions.split_at(self.n);
        head
    }
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_a_type_with_consts() {
        fn base<W: Window>() -> u64 {
            W::BASE.get()
        }
        fn size<W: Window>() -> u32 {
            W::SIZE
        }
        assert_eq!(base::<At<0x8004_0000, 4096>>(), 0x8004_0000);
        assert_eq!(size::<At<0x8004_0000, 4096>>(), 4096);
    }
}
