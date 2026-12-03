use hal::protection::{
    self,
    pmp::{self, Backend, Context, CsrAccess, EncodeError, Error, Register},
    InstallEffect, InstallFailure, PolicyRequest, Region, Rights,
};
use isa::pmp::{
    self as reference, Access, CsrIndex, CsrState, Decision, Denial, Entry, Parameters, Privilege,
};

fn request(base: u64, size: u64, rights: Rights) -> PolicyRequest<Context> {
    PolicyRequest {
        region: Region::new(base, size).unwrap(),
        rights,
        context: Context::MachineLocked,
    }
}

const READ: Rights = Rights::new(true, false, false);

fn check(entries: &[Entry], address: u64, access: Access) -> Decision {
    reference::check(
        Parameters {
            physical_address_bits: 32,
            grain: 0,
        },
        entries,
        Privilege::Machine,
        access,
        address,
        1,
    )
    .unwrap()
}

#[test]
fn exact_na4_napot_and_tor_edges_use_the_reference_matcher() {
    for (base, size) in [
        (0x100, 4),
        (0x200, 32),
        (0x304, 20),
        (0xffff_fffc, 4),
        (0, 1u64 << 32),
    ] {
        let encoding = pmp::encode(&[request(base, size, READ)], 16, true).unwrap();
        assert_eq!(
            check(&encoding.entries, base, Access::Read),
            Decision::Allow
        );
        assert_eq!(
            check(&encoding.entries, base + size - 1, Access::Read),
            Decision::Allow
        );
        assert_eq!(
            check(&encoding.entries, base, Access::Write),
            Decision::Deny(Denial::Permission)
        );
        if base > 0 {
            assert_eq!(
                check(&encoding.entries, base - 1, Access::Write),
                Decision::Allow
            );
        }
        if base + size < 1u64 << 32 {
            assert_eq!(
                check(&encoding.entries, base + size, Access::Write),
                Decision::Allow
            );
        }
    }
}

#[test]
fn rejects_invalid_layouts_without_widening() {
    let write_only = Rights::new(false, true, false);
    assert_eq!(
        pmp::encode(&[request(0, 4, write_only)], 16, true),
        Err(EncodeError::Rights)
    );
    assert_eq!(
        pmp::encode(&[request(2, 4, READ)], 16, true),
        Err(EncodeError::Alignment)
    );
    assert_eq!(
        pmp::encode(&[request(0xffff_fffc, 8, READ)], 16, true),
        Err(EncodeError::AddressWidth)
    );
    assert_eq!(
        pmp::encode(&[request(0xffff_fff4, 12, READ)], 16, true),
        Err(EncodeError::AddressWidth)
    );
    assert_eq!(
        pmp::encode(&[request(0x100, 12, READ)], 1, true),
        Err(EncodeError::Capacity)
    );
    assert_eq!(
        pmp::encode(
            &[request(0x100, 16, READ), request(0x108, 8, READ)],
            16,
            true
        ),
        Err(EncodeError::Overlap)
    );
    assert_eq!(pmp::encode(&[], 17, true), Err(EncodeError::Capacity));
}

#[test]
fn unlocked_entries_do_not_enforce_machine_permissions() {
    let policy = request(0x100, 16, READ);
    let unlocked = pmp::encode(&[policy], 16, false).unwrap();
    let locked = pmp::encode(&[policy], 16, true).unwrap();
    assert_eq!(
        check(&unlocked.entries, 0x100, Access::Write),
        Decision::Allow
    );
    assert_eq!(
        check(&locked.entries, 0x100, Access::Write),
        Decision::Deny(Denial::Permission)
    );
}

#[derive(Default)]
struct Fake {
    state: CsrState,
    ignore_address: bool,
    ignore_config: bool,
    coerce_config: bool,
    writes: usize,
}

impl CsrAccess for Fake {
    fn read_config(&mut self, index: usize) -> u32 {
        self.state.config(CsrIndex::new(index as u8).unwrap())
    }
    fn read_address(&mut self, index: usize) -> u32 {
        self.state.address(CsrIndex::new(index as u8).unwrap())
    }
    fn write_config(&mut self, index: usize, value: u32) {
        self.writes += 1;
        if !self.ignore_config {
            self.state.write_config(
                CsrIndex::new(index as u8).unwrap(),
                if self.coerce_config {
                    value & !1
                } else {
                    value
                },
            );
        }
    }
    fn write_address(&mut self, index: usize, value: u32) {
        self.writes += 1;
        if !self.ignore_address {
            self.state
                .write_address(CsrIndex::new(index as u8).unwrap(), value);
        }
    }
}

#[test]
fn installs_through_contract_and_lock_is_write_once() {
    let mut backend = Backend::new(Fake::default());
    let policy = request(0x104, 20, READ);
    let result = protection::install(&mut backend, policy).unwrap();
    assert_eq!(result.requested, policy);
    assert_eq!(result.effective, policy);
    let mut fake = backend.into_inner();
    assert_eq!(
        fake.state.check(Access::Write, 0x104, 1).unwrap(),
        Decision::Deny(Denial::Permission)
    );
    assert_eq!(
        fake.state.check(Access::Write, 0x103, 1).unwrap(),
        Decision::Allow
    );
    let before = fake.state;
    fake.write_address(0, 0);
    fake.write_address(1, 0);
    fake.write_config(0, 0);
    assert_eq!(fake.state, before);
}

#[test]
fn readback_failure_never_claims_the_request_was_applied() {
    for (ignore_address, ignore_config, register) in [
        (true, false, Register::Address(0)),
        (false, true, Register::Config(0)),
    ] {
        let mut backend = Backend::new(Fake {
            ignore_address,
            ignore_config,
            ..Fake::default()
        });
        let error = protection::install(&mut backend, request(0x100, 16, READ)).unwrap_err();
        assert!(
            matches!(error.reason, InstallFailure::Backend(Error::Readback { register: r, .. }) if r == register)
        );
        assert_eq!(
            error.effect,
            InstallEffect::PossiblyPartial { observed: None }
        );
    }
}

#[test]
fn coerced_locked_config_is_reported_as_partial_not_requested_policy() {
    let mut backend = Backend::new(Fake {
        coerce_config: true,
        ..Fake::default()
    });
    let error = protection::install(&mut backend, request(0x100, 16, READ)).unwrap_err();
    assert!(matches!(
        error.reason,
        InstallFailure::Backend(Error::Readback {
            register: Register::Config(0),
            ..
        })
    ));
    assert_eq!(
        error.effect,
        InstallEffect::PossiblyPartial { observed: None }
    );
    let mut fake = backend.into_inner();
    assert_eq!(
        fake.state.check(Access::Read, 0x100, 1).unwrap(),
        Decision::Deny(Denial::Permission)
    );
    let before = fake.state;
    fake.write_config(0, 0);
    assert_eq!(fake.state, before);
}

#[test]
fn multiple_encodings_preserve_priority_and_partial_match() {
    let policies = [
        request(0x100, 12, READ),
        request(0x10c, 4, Rights::new(true, true, false)),
    ];
    let encoding = pmp::encode(&policies, 16, true).unwrap();
    assert_eq!(encoding.len, 3);
    assert_eq!(
        check(&encoding.entries, 0x10c, Access::Write),
        Decision::Allow
    );
    assert_eq!(
        reference::check(
            Parameters {
                physical_address_bits: 32,
                grain: 0
            },
            &encoding.entries,
            Privilege::Machine,
            Access::Read,
            0x108,
            8,
        )
        .unwrap(),
        Decision::Deny(Denial::PartialMatch)
    );
}

#[test]
fn existing_locked_tor_protects_its_predecessor_and_overlaps_are_rejected() {
    let mut fake = Fake::default();
    fake.write_address(0, 0x40);
    fake.write_address(1, 0x80);
    fake.write_config(0, 0x8900);
    let mut backend = Backend::new(fake);
    let overlap = protection::install(&mut backend, request(0x180, 4, READ)).unwrap_err();
    assert_eq!(overlap.reason, InstallFailure::Backend(Error::Overlap));
    assert_eq!(overlap.effect, InstallEffect::NotApplied);
    let policy = request(0x400, 4, READ);
    protection::install(&mut backend, policy).unwrap();
    let fake = backend.into_inner();
    assert_eq!(fake.state.address(CsrIndex::new(0).unwrap()), 0x40);
    assert_eq!(fake.state.address(CsrIndex::new(2).unwrap()), 0x100);
}

#[test]
fn tor_layout_can_cross_config_banks_without_disturbing_locked_neighbors() {
    let mut fake = Fake::default();
    fake.write_config(0, 0x0080_8080);
    let mut backend = Backend::new(fake);
    let policy = request(0x104, 20, READ);
    assert_eq!(
        protection::install(&mut backend, policy).unwrap().effective,
        policy
    );
    let fake = backend.into_inner();
    assert_eq!(fake.state.config(CsrIndex::new(0).unwrap()), 0x0080_8080);
    assert_eq!(fake.state.address(CsrIndex::new(3).unwrap()), 0x41);
    assert_eq!(fake.state.address(CsrIndex::new(4).unwrap()), 0x46);
    assert_eq!(fake.state.config(CsrIndex::new(1).unwrap()) & 0xff, 0x89);
    assert_eq!(
        fake.state.check(Access::Write, 0x104, 1).unwrap(),
        Decision::Deny(Denial::Permission)
    );
}

#[test]
fn full_bank_and_preflight_rejections_have_no_side_effects() {
    let mut fake = Fake::default();
    for i in 0..4 {
        fake.write_config(i, 0x8080_8080);
    }
    fake.writes = 0;
    let mut backend = Backend::new(fake);
    let error = protection::install(&mut backend, request(0x100, 4, READ)).unwrap_err();
    assert_eq!(error.reason, InstallFailure::Backend(Error::Capacity));
    assert_eq!(error.effect, InstallEffect::NotApplied);
    let error = protection::install(
        &mut backend,
        request(0x100, 4, Rights::new(false, true, false)),
    )
    .unwrap_err();
    assert_eq!(error.reason, InstallFailure::UnrepresentableRights);
    assert_eq!(backend.into_inner().writes, 0);
}
