//! A target-neutral seam for requesting and installing region protection.
//!
//! A successful [`install`] reports both the requested policy and the backend's effective
//! policy. It rejects unsupported contexts, unrepresentable ranges or rights, no-ops, changed
//! ranges or contexts, and effective rights wider than requested. A narrower effective policy
//! is returned explicitly for the caller to inspect.
//!
//! Context is an associated backend type because privilege levels and fault records are not
//! universal. This crate defines no hardware backend; the recording backend in the tests only
//! exercises this seam and says nothing about hosted operating-system support. Preflight errors
//! mean the backend was not called. Backend failures carry an explicit effect state; callers must
//! not infer that a failed installation left hardware unchanged.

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
