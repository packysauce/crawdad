//! A target-neutral seam for requesting and installing region protection.
//!
//! A successful [`install`] reports both the requested policy and the backend's effective
//! policy. It rejects unsupported contexts, unrepresentable ranges or rights, no-ops, changed
//! ranges or contexts, and effective rights wider than requested. A narrower effective policy
//! is returned explicitly for the caller to inspect.
//!
//! Context is an associated backend type because privilege levels and fault records are not
//! universal. This crate defines no hardware backend; the recording backend in the tests only
//! exercises this seam and says nothing about hosted operating-system support.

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

/// A nonempty byte range within a 64-bit address space.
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
    NoOp,
    Unsupported,
    Unrepresentable,
}

/// Why an installation request was not accepted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallError<E> {
    UnsupportedContext,
    UnsupportedOperation,
    UnrepresentableRange,
    UnrepresentableRights,
    UnrepresentablePolicy,
    NoOp,
    EffectivePolicyMismatch,
    WidenedRights {
        requested: Rights,
        effective: Rights,
    },
    InvalidCapabilities,
    Backend(E),
}

/// The open set of target-specific protection installers.
///
/// Implementations must return [`BackendOutcome::NoOp`] when they did not apply the request.
pub trait ProtectionBackend {
    type Context: Copy + Eq + 'static;
    type Error;

    fn capabilities(&self, context: &Self::Context) -> Result<Capabilities, CapabilityError>;

    fn install(
        &mut self,
        requested: PolicyRequest<Self::Context>,
    ) -> Result<BackendOutcome<Self::Context>, Self::Error>;
}

/// Request protection from an injected backend and retain both policy views.
///
/// Capability checks happen before the backend is called. Effective range and context must
/// match the request; an effective permission may be narrower but never wider.
pub fn install<B: ProtectionBackend>(
    backend: &mut B,
    requested: PolicyRequest<B::Context>,
) -> Result<PolicyResult<B::Context>, InstallError<B::Error>> {
    let capabilities = backend
        .capabilities(&requested.context)
        .map_err(|CapabilityError::UnsupportedContext| InstallError::UnsupportedContext)?;
    if capabilities.address_bits == 0
        || capabilities.address_bits > 64
        || capabilities.granularity == 0
    {
        return Err(InstallError::InvalidCapabilities);
    }

    let address_limit = 1u128 << capabilities.address_bits;
    let region_end = requested.region.end();
    if region_end > address_limit
        || requested.region.base() % capabilities.granularity != 0
        || requested.region.size() % capabilities.granularity != 0
    {
        return Err(InstallError::UnrepresentableRange);
    }
    if !capabilities.rights.contains(&requested.rights) {
        return Err(InstallError::UnrepresentableRights);
    }

    match backend.install(requested).map_err(InstallError::Backend)? {
        BackendOutcome::Installed(effective) => {
            if effective.region != requested.region || effective.context != requested.context {
                return Err(InstallError::EffectivePolicyMismatch);
            }
            if !capabilities.rights.contains(&effective.rights) {
                return Err(InstallError::EffectivePolicyMismatch);
            }
            if (effective.rights.read && !requested.rights.read)
                || (effective.rights.write && !requested.rights.write)
                || (effective.rights.execute && !requested.rights.execute)
            {
                return Err(InstallError::WidenedRights {
                    requested: requested.rights,
                    effective: effective.rights,
                });
            }
            Ok(PolicyResult {
                requested,
                effective,
            })
        }
        BackendOutcome::NoOp => Err(InstallError::NoOp),
        BackendOutcome::Unsupported => Err(InstallError::UnsupportedOperation),
        BackendOutcome::Unrepresentable => Err(InstallError::UnrepresentablePolicy),
    }
}
