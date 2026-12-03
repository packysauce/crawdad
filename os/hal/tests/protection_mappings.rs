use hal::protection::{
    install, BackendFailure, BackendOutcome, BackendRejection, Capabilities, CapabilityError,
    InstallEffect, InstallFailure, PolicyRequest, ProtectionBackend, Region, Rights,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Context {
    X86User,
    ArmEl0,
}

const fn page(base: u64) -> Region {
    match Region::new(base, 0x1000) {
        Ok(region) => region,
        Err(_) => panic!("invalid example region"),
    }
}

const X86_CODE: PolicyRequest<Context> = PolicyRequest {
    region: page(0x4000),
    rights: Rights::new(true, false, true),
    context: Context::X86User,
};
const ARM_DATA: PolicyRequest<Context> = PolicyRequest {
    region: page(0x8000),
    rights: Rights::new(true, true, false),
    context: Context::ArmEl0,
};

const _: () = {
    assert!(X86_CODE.region.base() == 0x4000 && X86_CODE.region.size() == 0x1000);
    assert!(X86_CODE.rights.read && !X86_CODE.rights.write && X86_CODE.rights.execute);
    assert!(matches!(X86_CODE.context, Context::X86User));
    assert!(ARM_DATA.region.base() == 0x8000 && ARM_DATA.region.size() == 0x1000);
    assert!(ARM_DATA.rights.read && ARM_DATA.rights.write && !ARM_DATA.rights.execute);
    assert!(matches!(ARM_DATA.context, Context::ArmEl0));
};

// A deliberately incomplete subset for the assumptions in the design notes.
const EXAMPLE_RIGHTS: &[Rights] = &[
    Rights::new(true, false, true),
    Rights::new(true, true, false),
];

struct PreflightOnly {
    address_bits: u8,
    called: bool,
}

impl ProtectionBackend for PreflightOnly {
    type Context = Context;
    type Error = ();

    fn capabilities(&self, _: &Context) -> Result<Capabilities, CapabilityError> {
        Ok(Capabilities {
            rights: EXAMPLE_RIGHTS,
            address_bits: self.address_bits,
            granularity: 0x1000,
        })
    }

    fn install(
        &mut self,
        _: PolicyRequest<Context>,
    ) -> Result<BackendOutcome<Context>, BackendFailure<Context, ()>> {
        self.called = true;
        Ok(BackendOutcome::Rejected {
            reason: BackendRejection::Unsupported,
            effect: InstallEffect::NotApplied,
        })
    }
}

#[test]
fn example_requests_pass_preflight_but_no_backend_installs_them() {
    for request in [X86_CODE, ARM_DATA] {
        let mut backend = PreflightOnly {
            address_bits: 48,
            called: false,
        };
        let error = install(&mut backend, request).unwrap_err();
        assert!(backend.called);
        assert_eq!(error.reason, InstallFailure::UnsupportedOperation);
        assert_eq!(error.effect, InstallEffect::NotApplied);
    }
}

#[test]
fn unsupported_rights_and_unaligned_ranges_fail_before_installation() {
    for context in [Context::X86User, Context::ArmEl0] {
        let mut backend = PreflightOnly {
            address_bits: 48,
            called: false,
        };
        let request = PolicyRequest {
            region: page(0x4000),
            rights: Rights::new(false, true, false),
            context,
        };
        let error = install(&mut backend, request).unwrap_err();
        assert_eq!(error.reason, InstallFailure::UnrepresentableRights);
        assert_eq!(error.effect, InstallEffect::NotApplied);
        assert!(!backend.called);

        let request = PolicyRequest {
            region: Region::new(0x4001, 1).unwrap(),
            rights: Rights::new(true, true, false),
            context,
        };
        let error = install(&mut backend, request).unwrap_err();
        assert_eq!(error.reason, InstallFailure::UnrepresentableRange);
        assert_eq!(error.effect, InstallEffect::NotApplied);
        assert!(!backend.called);
    }
}

#[test]
fn address_width_does_not_model_x86_canonical_address_shape() {
    let high_canonical = PolicyRequest {
        region: page(0xffff_8000_0000_1000),
        ..X86_CODE
    };
    let noncanonical = PolicyRequest {
        region: page(0x0000_8000_0000_0000),
        ..X86_CODE
    };
    let mut width_48 = PreflightOnly {
        address_bits: 48,
        called: false,
    };
    let error = install(&mut width_48, high_canonical).unwrap_err();
    assert_eq!(error.reason, InstallFailure::UnrepresentableRange);
    assert!(!width_48.called);
    assert_eq!(
        install(&mut width_48, noncanonical).unwrap_err().reason,
        InstallFailure::UnsupportedOperation
    );
    assert!(width_48.called);

    let mut width_64 = PreflightOnly {
        address_bits: 64,
        called: false,
    };
    assert_eq!(
        install(&mut width_64, high_canonical).unwrap_err().reason,
        InstallFailure::UnsupportedOperation
    );
    assert!(width_64.called);
    width_64.called = false;
    assert_eq!(
        install(&mut width_64, noncanonical).unwrap_err().reason,
        InstallFailure::UnsupportedOperation
    );
    assert!(width_64.called);
}
