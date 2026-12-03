use hal::protection::{
    install, BackendFailure, BackendOutcome, BackendRejection, Capabilities, CapabilityError,
    InstallEffect, InstallError, InstallFailure, PolicyRequest, ProtectionBackend, Region, Rights,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    User,
    Machine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Device,
}

#[derive(Clone, Copy)]
enum Next {
    Install(Rights),
    InstallAt {
        region: Region,
        rights: Rights,
        context: Mode,
    },
    NoOp,
    Unsupported(InstallEffect<Mode>),
    Unrepresentable(InstallEffect<Mode>),
    Fail(InstallEffect<Mode>),
}

const RIGHTS: [Rights; 8] = [
    Rights::new(false, false, false),
    Rights::new(true, false, false),
    Rights::new(false, true, false),
    Rights::new(true, true, false),
    Rights::new(false, false, true),
    Rights::new(true, false, true),
    Rights::new(false, true, true),
    Rights::new(true, true, true),
];
const READ_ONLY_RIGHTS: [Rights; 1] = [Rights::new(true, false, false)];

struct Recorder {
    next: Next,
    recorded: Option<PolicyRequest<Mode>>,
    user_rights: &'static [Rights],
    machine_rights: Option<&'static [Rights]>,
    address_bits: u8,
    granularity: u64,
}

impl Recorder {
    fn new(next: Next) -> Self {
        Self {
            next,
            recorded: None,
            user_rights: &RIGHTS,
            machine_rights: Some(&RIGHTS),
            address_bits: 32,
            granularity: 1,
        }
    }

    fn user_only(next: Next) -> Self {
        Self {
            next,
            recorded: None,
            user_rights: &RIGHTS,
            machine_rights: None,
            address_bits: 32,
            granularity: 1,
        }
    }

    fn page_granular(next: Next) -> Self {
        Self {
            next,
            recorded: None,
            user_rights: &RIGHTS,
            machine_rights: Some(&RIGHTS),
            address_bits: 32,
            granularity: 0x1000,
        }
    }

    fn read_only(next: Next) -> Self {
        Self {
            next,
            recorded: None,
            user_rights: &READ_ONLY_RIGHTS,
            machine_rights: Some(&READ_ONLY_RIGHTS),
            address_bits: 32,
            granularity: 1,
        }
    }

    fn zero_granularity(next: Next) -> Self {
        Self {
            next,
            recorded: None,
            user_rights: &RIGHTS,
            machine_rights: Some(&RIGHTS),
            address_bits: 32,
            granularity: 0,
        }
    }

    fn machine_read_only(next: Next) -> Self {
        Self {
            next,
            recorded: None,
            user_rights: &RIGHTS,
            machine_rights: Some(&READ_ONLY_RIGHTS),
            address_bits: 32,
            granularity: 1,
        }
    }
}

impl ProtectionBackend for Recorder {
    type Context = Mode;
    type Error = Failure;

    fn capabilities(&self, context: &Self::Context) -> Result<Capabilities, CapabilityError> {
        let rights = match context {
            Mode::User => self.user_rights,
            Mode::Machine => self
                .machine_rights
                .ok_or(CapabilityError::UnsupportedContext)?,
        };
        Ok(Capabilities {
            rights,
            address_bits: self.address_bits,
            granularity: self.granularity,
        })
    }

    fn install(
        &mut self,
        requested: PolicyRequest<Self::Context>,
    ) -> Result<BackendOutcome<Self::Context>, BackendFailure<Self::Context, Self::Error>> {
        self.recorded = Some(requested);
        match self.next {
            Next::Install(rights) => Ok(BackendOutcome::Installed(PolicyRequest {
                rights,
                ..requested
            })),
            Next::InstallAt {
                region,
                rights,
                context,
            } => Ok(BackendOutcome::Installed(PolicyRequest {
                region,
                rights,
                context,
            })),
            Next::NoOp => Ok(BackendOutcome::Rejected {
                reason: BackendRejection::NoOp,
                effect: InstallEffect::NotApplied,
            }),
            Next::Unsupported(effect) => Ok(BackendOutcome::Rejected {
                reason: BackendRejection::Unsupported,
                effect,
            }),
            Next::Unrepresentable(effect) => Ok(BackendOutcome::Rejected {
                reason: BackendRejection::Unrepresentable,
                effect,
            }),
            Next::Fail(effect) => Err(BackendFailure {
                error: Failure::Device,
                effect,
            }),
        }
    }
}

fn caller(
    backend: &mut impl ProtectionBackend<Context = Mode, Error = Failure>,
    region: Region,
    context: Mode,
    rights: Rights,
) -> Result<hal::protection::PolicyResult<Mode>, InstallError<Mode, Failure>> {
    install(
        backend,
        PolicyRequest {
            region,
            rights,
            context,
        },
    )
}

fn assert_not_applied(error: InstallError<Mode, Failure>, reason: InstallFailure<Failure>) {
    assert_eq!(error.reason, reason);
    assert_eq!(error.effect, InstallEffect::NotApplied);
}

#[test]
fn caller_injects_backend_and_observes_requested_and_effective_policy() {
    let requested = Rights::new(true, true, false);
    let effective = Rights::new(true, false, false);
    let mut backend = Recorder::new(Next::Install(effective));

    let region = Region::new(0x1000, 0x1000).unwrap();
    let result = caller(&mut backend, region, Mode::User, requested).unwrap();

    assert_eq!(
        backend.recorded,
        Some(PolicyRequest {
            region,
            rights: requested,
            context: Mode::User,
        })
    );
    assert_eq!(result.requested.rights, requested);
    assert_eq!(result.effective.rights, effective);
    assert_eq!(result.effective.region, result.requested.region);
    assert_eq!(result.effective.context, result.requested.context);
}

#[test]
fn unsupported_context_is_rejected_before_backend_installation() {
    let mut backend = Recorder::user_only(Next::Install(Rights::new(false, false, false)));

    let result = caller(
        &mut backend,
        Region::new(0x1000, 0x1000).unwrap(),
        Mode::Machine,
        Rights::new(true, false, false),
    );

    assert_not_applied(result.unwrap_err(), InstallFailure::UnsupportedContext);
    assert_eq!(backend.recorded, None);
}

#[test]
fn address_outside_backend_width_is_unrepresentable() {
    let mut backend = Recorder::new(Next::Install(Rights::new(true, false, false)));

    let result = caller(
        &mut backend,
        Region::new(0x1_0000_0000, 0x1000).unwrap(),
        Mode::User,
        Rights::new(true, false, false),
    );

    assert_not_applied(result.unwrap_err(), InstallFailure::UnrepresentableRange);
    assert_eq!(backend.recorded, None);
}

#[test]
fn region_not_aligned_to_backend_granularity_is_unrepresentable() {
    let mut backend = Recorder::page_granular(Next::Install(Rights::new(true, false, false)));

    let result = caller(
        &mut backend,
        Region::new(0x1100, 0x1000).unwrap(),
        Mode::User,
        Rights::new(true, false, false),
    );

    assert_not_applied(result.unwrap_err(), InstallFailure::UnrepresentableRange);
    assert_eq!(backend.recorded, None);
}

#[test]
fn rights_not_advertised_by_backend_are_unrepresentable() {
    let mut backend = Recorder::read_only(Next::Install(Rights::new(true, false, false)));

    let result = caller(
        &mut backend,
        Region::new(0x1000, 0x1000).unwrap(),
        Mode::User,
        Rights::new(true, true, false),
    );

    assert_not_applied(result.unwrap_err(), InstallFailure::UnrepresentableRights);
    assert_eq!(backend.recorded, None);
}

#[test]
fn backend_cannot_silently_widen_requested_rights() {
    let requested = Rights::new(true, false, false);
    let effective = Rights::new(true, true, false);
    let mut backend = Recorder::new(Next::Install(effective));

    let result = caller(
        &mut backend,
        Region::new(0x1000, 0x1000).unwrap(),
        Mode::User,
        requested,
    );

    let error = result.unwrap_err();
    assert_eq!(error.reason, InstallFailure::WidenedRights);
    assert_eq!(
        error.requested,
        PolicyRequest {
            region: Region::new(0x1000, 0x1000).unwrap(),
            rights: requested,
            context: Mode::User,
        }
    );
    assert_eq!(
        error.effect,
        InstallEffect::Applied(PolicyRequest {
            region: Region::new(0x1000, 0x1000).unwrap(),
            rights: effective,
            context: Mode::User,
        })
    );
}

#[test]
fn no_op_is_an_error_and_backend_failures_are_preserved() {
    let region = Region::new(0x1000, 0x1000).unwrap();
    let rights = Rights::new(true, false, false);
    let mut no_op = Recorder::new(Next::NoOp);

    assert_not_applied(
        caller(&mut no_op, region, Mode::User, rights).unwrap_err(),
        InstallFailure::NoOp,
    );
    assert_eq!(
        no_op.recorded,
        Some(PolicyRequest {
            region,
            rights,
            context: Mode::User,
        })
    );

    let mut failing = Recorder::new(Next::Fail(InstallEffect::NotApplied));
    let failure = caller(&mut failing, region, Mode::User, rights).unwrap_err();
    assert_eq!(failure.reason, InstallFailure::Backend(Failure::Device));
    assert_eq!(failure.effect, InstallEffect::NotApplied);
    assert_eq!(
        failing.recorded,
        Some(PolicyRequest {
            region,
            rights,
            context: Mode::User,
        })
    );

    let partial = InstallEffect::PossiblyPartial {
        observed: Some(PolicyRequest {
            region,
            rights,
            context: Mode::User,
        }),
    };
    let mut uncertain = Recorder::new(Next::Fail(partial));
    let failure = caller(&mut uncertain, region, Mode::User, rights).unwrap_err();
    assert_eq!(failure.reason, InstallFailure::Backend(Failure::Device));
    assert_eq!(failure.effect, partial);
}

#[test]
fn backend_effective_scope_must_match_the_request() {
    let requested = Rights::new(true, false, false);
    let region = Region::new(0x1000, 0x1000).unwrap();
    let other_region = Region::new(0x2000, 0x1000).unwrap();

    let requested_policy = PolicyRequest {
        region,
        rights: requested,
        context: Mode::User,
    };
    let effective_policy = PolicyRequest {
        region,
        rights: requested,
        context: Mode::Machine,
    };
    let mut wrong_context = Recorder::new(Next::InstallAt {
        region,
        rights: requested,
        context: Mode::Machine,
    });
    let context_error = caller(&mut wrong_context, region, Mode::User, requested).unwrap_err();
    assert_eq!(
        context_error.reason,
        InstallFailure::EffectivePolicyMismatch
    );
    assert_eq!(context_error.requested, requested_policy);
    assert_eq!(
        context_error.effect,
        InstallEffect::Applied(effective_policy)
    );

    let effective_policy = PolicyRequest {
        region: other_region,
        rights: requested,
        context: Mode::User,
    };
    let mut wrong_region = Recorder::new(Next::InstallAt {
        region: other_region,
        rights: requested,
        context: Mode::User,
    });
    let region_error = caller(&mut wrong_region, region, Mode::User, requested).unwrap_err();
    assert_eq!(region_error.reason, InstallFailure::EffectivePolicyMismatch);
    assert_eq!(region_error.requested, requested_policy);
    assert_eq!(
        region_error.effect,
        InstallEffect::Applied(effective_policy)
    );
}

#[test]
fn region_range_checks_cover_the_last_64_bit_address() {
    assert_eq!(Region::new(0, 0), Err(hal::protection::RegionError::Empty));
    assert_eq!(
        Region::new(u64::MAX, 2),
        Err(hal::protection::RegionError::Overflow)
    );
    let last_byte = Region::new(u64::MAX, 1).unwrap();
    assert_eq!(last_byte.base(), u64::MAX);
    assert_eq!(last_byte.size(), 1);
    assert_eq!(last_byte.end(), 1u128 << 64);
}

#[test]
fn backend_reports_unsupported_and_unrepresentable_outcomes_explicitly() {
    let region = Region::new(0x1000, 0x1000).unwrap();
    let rights = Rights::new(true, false, false);
    let partial = InstallEffect::PossiblyPartial { observed: None };
    let mut unsupported = Recorder::new(Next::Unsupported(partial));
    let error = caller(&mut unsupported, region, Mode::User, rights).unwrap_err();
    assert_eq!(error.reason, InstallFailure::UnsupportedOperation);
    assert_eq!(error.effect, partial);

    let mut unrepresentable = Recorder::new(Next::Unrepresentable(InstallEffect::NotApplied));
    assert_not_applied(
        caller(&mut unrepresentable, region, Mode::User, rights).unwrap_err(),
        InstallFailure::UnrepresentablePolicy,
    );
}

#[test]
fn malformed_backend_capabilities_fail_before_installation() {
    let mut backend = Recorder::zero_granularity(Next::Install(Rights::new(false, false, false)));

    let result = caller(
        &mut backend,
        Region::new(0x1000, 0x1000).unwrap(),
        Mode::User,
        Rights::new(true, false, false),
    );

    assert_not_applied(result.unwrap_err(), InstallFailure::InvalidCapabilities);
    assert_eq!(backend.recorded, None);
}

#[test]
fn representability_can_differ_by_execution_context() {
    let mut backend = Recorder::machine_read_only(Next::Install(Rights::new(true, false, false)));

    let result = caller(
        &mut backend,
        Region::new(0x1000, 0x1000).unwrap(),
        Mode::Machine,
        Rights::new(true, true, false),
    );

    assert_not_applied(result.unwrap_err(), InstallFailure::UnrepresentableRights);
    assert_eq!(backend.recorded, None);
}
