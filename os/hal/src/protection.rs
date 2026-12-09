//! A target-neutral seam for requesting and installing region protection.
//!
//! A successful [`install`] reports both the requested policy and the backend's effective
//! policy. It rejects unsupported contexts, unrepresentable ranges or rights, no-ops, changed
//! ranges or contexts, and effective rights wider than requested. A narrower effective policy
//! is returned explicitly for the caller to inspect.
//!
//! Context is an associated backend type because privilege levels and fault records are not
//! universal. The Pocket PMP backend is opt-in and does not establish hosted OS support. Preflight errors
//! mean the backend was not called. Backend failures carry an explicit effect state; callers must
//! not infer that a failed installation left hardware unchanged.

pub mod pmp;

/// Requested read, write and execute rights for a region.
///
/// Every combination, including no rights and write-only, is valid input. A backend must report
/// combinations it cannot represent rather than coercing them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rights {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

impl Rights {
    pub const fn new(read: bool, write: bool, execute: bool) -> Self {
        Self {
            read,
            write,
            execute,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match (self.read, self.write, self.execute) {
            (false, false, false) => "---",
            (false, false, true) => "--x",
            (false, true, false) => "-w-",
            (false, true, true) => "-wx",
            (true, false, false) => "r--",
            (true, false, true) => "r-x",
            (true, true, false) => "rw-",
            (true, true, true) => "rwx",
        }
    }
}

/// Rights, as a type.
///
/// A device's access is not a runtime opinion: a console is written to, a timer is read and
/// written, a screen is written through a window that is never read back. Saying so in the type
/// means the wrong access fails to compile instead of failing at the machine.
///
/// The bits are the ones `isa::pmp` already names — [`Rights::pmp_bits`] is built from
/// `permission_bit`, so this vocabulary and the protection hardware's cannot drift.
pub trait RightsOf {
    const RIGHTS: Rights;
}

/// No access at all. A region exists but nothing may touch it.
pub struct None;
/// Read only.
pub struct R;
/// Write only.
pub struct W;
/// Read and write.
pub struct RW;
/// Read and execute.
pub struct RX;
/// Execute only. Unusual on a device and expressible by the encoding, so it exists: a table that
/// can name seven of eight patterns is a table with a hole in it.
pub struct X;
/// Write and execute — legal in the encoding, refused by most protection backends.
pub struct WX;
/// Read, write and execute.
pub struct RWX;

impl RightsOf for None {
    const RIGHTS: Rights = Rights::new(false, false, false);
}
impl RightsOf for R {
    const RIGHTS: Rights = Rights::new(true, false, false);
}
impl RightsOf for W {
    const RIGHTS: Rights = Rights::new(false, true, false);
}
impl RightsOf for RW {
    const RIGHTS: Rights = Rights::new(true, true, false);
}
impl RightsOf for RX {
    const RIGHTS: Rights = Rights::new(true, false, true);
}
impl RightsOf for X {
    const RIGHTS: Rights = Rights::new(false, false, true);
}
impl RightsOf for WX {
    const RIGHTS: Rights = Rights::new(false, true, true);
}
impl RightsOf for RWX {
    const RIGHTS: Rights = Rights::new(true, true, true);
}

/// The two directions of one bridge: an MMIO window's permission is a set of rights, and a set of
/// rights is a window permission. `ReadOnly` was always `r--`; now it says so.
impl RightsOf for crate::mmio::ReadOnly {
    const RIGHTS: Rights = Rights::new(true, false, false);
}
impl RightsOf for crate::mmio::WriteOnly {
    const RIGHTS: Rights = Rights::new(false, true, false);
}
impl RightsOf for crate::mmio::ReadWrite {
    const RIGHTS: Rights = Rights::new(true, true, false);
}

impl Rights {
    /// The `pmpcfg` permission bits these rights ask for, from `isa::pmp`'s own encoding.
    ///
    /// `hal` does not invent a second `r|w|x` shift: the numbers come from the same [`Access`] the
    /// matcher and the generated RTL use, so a bit that moves in the ISA moves here too.
    ///
    /// [`Access`]: isa::pmp::Access
    pub const fn pmp_bits(self) -> u8 {
        let mut bits = 0;
        if self.read {
            bits |= isa::pmp::permission_bit(isa::pmp::Access::Read);
        }
        if self.write {
            bits |= isa::pmp::permission_bit(isa::pmp::Access::Write);
        }
        if self.execute {
            bits |= isa::pmp::permission_bit(isa::pmp::Access::Execute);
        }
        bits
    }
}

/// A nonempty byte range within a 64-bit address space.
///
/// # Here be page tables
///
/// Unlike `soc::machine::Region`, this one is **virtual** — the addresses a caller asked to be
/// protected, which a backend maps onto whatever the architecture calls a translation. The two
/// share a name and mean different things on purpose: one is what the bus decodes, the other is
/// what a process sees. `docs/protection-x86-64.md` and `docs/protection-aarch64.md` are the
/// candidates for the second, and both say it outright.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    base: u64,
    size: u64,
}

impl Region {
    pub const fn new(base: u64, size: u64) -> Result<Self, RegionError> {
        if size == 0 {
            return Err(RegionError::Empty);
        }
        if (base as u128) + (size as u128) > (1u128 << 64) {
            return Err(RegionError::Overflow);
        }
        Ok(Self { base, size })
    }

    pub const fn base(self) -> u64 {
        self.base
    }

    pub const fn size(self) -> u64 {
        self.size
    }

    /// Exclusive end; `u128` represents the endpoint immediately after `u64::MAX`.
    pub const fn end(self) -> u128 {
        (self.base as u128) + (self.size as u128)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegionError {
    Empty,
    Overflow,
}

/// Per-context rights and address constraints a backend can represent.
///
/// `granularity` is a positive byte alignment and need not be a power of two.
#[derive(Clone, Copy)]
pub struct Capabilities {
    /// Exact requested rights combinations enforceable in the queried context.
    pub rights: &'static [Rights],
    /// Number of address bits accepted by this backend.
    pub address_bits: u8,
    /// Required alignment for both range base and size, in bytes.
    pub granularity: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CapabilityError {
    UnsupportedContext,
}

/// The request passed through the injectable backend seam.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PolicyRequest<C> {
    pub region: Region,
    pub rights: Rights,
    pub context: C,
}

/// The request and effective policy returned after a successful installation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PolicyResult<C> {
    pub requested: PolicyRequest<C>,
    pub effective: PolicyRequest<C>,
}

/// What a backend did with one request. `Installed` is a claim that the policy was applied,
/// not merely accepted or already absent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BackendOutcome<C> {
    Installed(PolicyRequest<C>),
    Rejected {
        reason: BackendRejection,
        effect: InstallEffect<C>,
    },
}

/// Why a backend rejected a request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BackendRejection {
    NoOp,
    Unsupported,
    Unrepresentable,
}

/// What is known about protection state after an install attempt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallEffect<C> {
    /// The backend guarantees this request did not change protection state.
    NotApplied,
    /// The backend knows this policy is installed.
    Applied(PolicyRequest<C>),
    /// The backend cannot guarantee whether or how much of the request took effect.
    PossiblyPartial {
        /// A best-known policy snapshot, if one was observed; it may not describe all effects.
        observed: Option<PolicyRequest<C>>,
    },
}

/// A backend error with the state certainty available at the failure point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BackendFailure<C, E> {
    pub error: E,
    pub effect: InstallEffect<C>,
}

/// Why an installation request did not produce an accepted result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallFailure<E> {
    UnsupportedContext,
    UnsupportedOperation,
    UnrepresentableRange,
    UnrepresentableRights,
    UnrepresentablePolicy,
    NoOp,
    EffectivePolicyMismatch,
    WidenedRights,
    InvalidCapabilities,
    Backend(E),
}

/// A failed installation, including the original request and any observed side effects.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstallError<C, E> {
    pub requested: PolicyRequest<C>,
    pub reason: InstallFailure<E>,
    pub effect: InstallEffect<C>,
}

impl<C, E> InstallError<C, E> {
    fn not_applied(requested: PolicyRequest<C>, reason: InstallFailure<E>) -> Self {
        Self {
            requested,
            reason,
            effect: InstallEffect::NotApplied,
        }
    }

    fn applied(
        requested: PolicyRequest<C>,
        reason: InstallFailure<E>,
        effective: PolicyRequest<C>,
    ) -> Self {
        Self {
            requested,
            reason,
            effect: InstallEffect::Applied(effective),
        }
    }
}

/// The open set of target-specific protection installers.
///
/// Capability queries must not change protection state. An install error or rejection must
/// report [`InstallEffect`] explicitly; use `NotApplied` only when the backend can guarantee it,
/// and `PossiblyPartial` whenever side effects are incomplete or uncertain.
pub trait ProtectionBackend {
    type Context: Copy + Eq + 'static;
    type Error;

    fn capabilities(&self, context: &Self::Context) -> Result<Capabilities, CapabilityError>;

    fn install(
        &mut self,
        requested: PolicyRequest<Self::Context>,
    ) -> Result<BackendOutcome<Self::Context>, BackendFailure<Self::Context, Self::Error>>;
}

/// Request protection from an injected backend and retain both policy views.
///
/// Capability checks happen before the backend is called. Effective range and context must
/// match the request; an effective permission may be narrower but never wider.
pub fn install<B: ProtectionBackend>(
    backend: &mut B,
    requested: PolicyRequest<B::Context>,
) -> Result<PolicyResult<B::Context>, InstallError<B::Context, B::Error>> {
    let capabilities = match backend.capabilities(&requested.context) {
        Ok(capabilities) => capabilities,
        Err(CapabilityError::UnsupportedContext) => {
            return Err(InstallError::not_applied(
                requested,
                InstallFailure::UnsupportedContext,
            ));
        }
    };
    if capabilities.address_bits == 0
        || capabilities.address_bits > 64
        || capabilities.granularity == 0
    {
        return Err(InstallError::not_applied(
            requested,
            InstallFailure::InvalidCapabilities,
        ));
    }

    let address_limit = 1u128 << capabilities.address_bits;
    let region_end = requested.region.end();
    if region_end > address_limit
        || requested.region.base() % capabilities.granularity != 0
        || requested.region.size() % capabilities.granularity != 0
    {
        return Err(InstallError::not_applied(
            requested,
            InstallFailure::UnrepresentableRange,
        ));
    }
    if !capabilities.rights.contains(&requested.rights) {
        return Err(InstallError::not_applied(
            requested,
            InstallFailure::UnrepresentableRights,
        ));
    }

    let outcome = match backend.install(requested) {
        Ok(outcome) => outcome,
        Err(failure) => {
            return Err(InstallError {
                requested,
                reason: InstallFailure::Backend(failure.error),
                effect: failure.effect,
            });
        }
    };
    match outcome {
        BackendOutcome::Installed(effective) => {
            if effective.region != requested.region || effective.context != requested.context {
                return Err(InstallError::applied(
                    requested,
                    InstallFailure::EffectivePolicyMismatch,
                    effective,
                ));
            }
            if !capabilities.rights.contains(&effective.rights) {
                return Err(InstallError::applied(
                    requested,
                    InstallFailure::EffectivePolicyMismatch,
                    effective,
                ));
            }
            if (effective.rights.read && !requested.rights.read)
                || (effective.rights.write && !requested.rights.write)
                || (effective.rights.execute && !requested.rights.execute)
            {
                return Err(InstallError::applied(
                    requested,
                    InstallFailure::WidenedRights,
                    effective,
                ));
            }
            Ok(PolicyResult {
                requested,
                effective,
            })
        }
        BackendOutcome::Rejected { reason, effect } => {
            let reason = match reason {
                BackendRejection::NoOp => InstallFailure::NoOp,
                BackendRejection::Unsupported => InstallFailure::UnsupportedOperation,
                BackendRejection::Unrepresentable => InstallFailure::UnrepresentablePolicy,
            };
            Err(InstallError {
                requested,
                reason,
                effect,
            })
        }
    }
}

#[cfg(test)]
mod rights_tests {
    use super::*;

    /// The marker's rights are the ones the string spells. `---`, `r--`, … are what a person reads
    /// in a table, so they are the check that the type and the prose agree.
    #[test]
    fn every_marker_says_what_it_means() {
        assert_eq!(None::RIGHTS.as_str(), "---");
        assert_eq!(R::RIGHTS.as_str(), "r--");
        assert_eq!(W::RIGHTS.as_str(), "-w-");
        assert_eq!(RW::RIGHTS.as_str(), "rw-");
        assert_eq!(RX::RIGHTS.as_str(), "r-x");
        assert_eq!(X::RIGHTS.as_str(), "--x");
        assert_eq!(WX::RIGHTS.as_str(), "-wx");
        assert_eq!(RWX::RIGHTS.as_str(), "rwx");
    }

    /// The same set of rights, said with the window vocabulary the MMIO layer already had.
    #[test]
    fn the_window_markers_are_rights() {
        use crate::mmio::{ReadOnly, ReadWrite, WriteOnly};
        assert_eq!(ReadOnly::RIGHTS, R::RIGHTS);
        assert_eq!(WriteOnly::RIGHTS, W::RIGHTS);
        assert_eq!(ReadWrite::RIGHTS, RW::RIGHTS);
    }

    /// `pmp_bits` is composed from `isa::pmp::permission_bit`, not from a second shift: the numbers
    /// are the ISA's. If the matcher moved a bit, this test moves with it.
    #[test]
    fn the_bits_are_the_isa_s_own() {
        use isa::pmp::{permission_bit, Access};
        assert_eq!(R::RIGHTS.pmp_bits(), permission_bit(Access::Read));
        assert_eq!(
            RW::RIGHTS.pmp_bits(),
            permission_bit(Access::Read) | permission_bit(Access::Write)
        );
        assert_eq!(
            RWX::RIGHTS.pmp_bits(),
            permission_bit(Access::Read)
                | permission_bit(Access::Write)
                | permission_bit(Access::Execute)
        );
        // Three bits, eight patterns, eight markers: the vocabulary is total, so any rights a
        // machine wants to declare can be said.
        let mut seen: Vec<u8> = [
            None::RIGHTS,
            R::RIGHTS,
            W::RIGHTS,
            X::RIGHTS,
            RW::RIGHTS,
            RX::RIGHTS,
            WX::RIGHTS,
            RWX::RIGHTS,
        ]
        .iter()
        .map(|r| r.pmp_bits())
        .collect();
        seen.sort_unstable();
        assert_eq!(seen, vec![0, 1, 2, 3, 4, 5, 6, 7]);
    }
}
