//! The same table, read as a program: the machine fills the kernel's HAL.
//!
//! The wiring is a function of the table, not a second list beside it. Every `mmio` region is
//! dispatched by name to the driver that needs it, and an `mmio` region with no driver is a
//! compile-time panic — so adding a device to the table and forgetting to wire it fails the
//! build, instead of leaving an address nothing can reach.
//!
//! `ram` regions are memory, not devices: the HAL has no opinion about them — except the one the
//! kernel draws on, which it binds like any other need because a kernel with no screen and no
//! console has no way to be read at all.

use crate::cap::Capability;
use crate::machine::{
    Console as ConsoleCap, Exit as ExitCap, Framebuffer as FramebufferCap, Timer as TimerCap,
};
use hal::protection::Rights;
use hal::{Console, ConsoleDevice, Exit, Hal, Screen, Soc, Timer, TimerDevice};

use crate::machine::{Board, Hifive, Kind, Pocket, QemuVirt};
use crate::validate::str_eq;
use crate::Region;

/// Bind every region the kernel needs to the device that needs it.
///
/// The table's name is the contract: `console` and `timer` are what the kernel's drivers ask
/// for, and a machine that calls its console `uart0` fails to build rather than booting blind.
/// The two bindings are different questions. `device` says who answers on the bus, and the
/// table refuses an mmio region without one. `wire` says what the *kernel* asks for: a
/// machine may offer a mailbox the kernel does not use yet, and that is not an error.
/// `Hal::seal` is what catches a needed device going unbound.
pub const fn wire<M: Board>(hal: &mut Hal) {
    let mut i = 0;
    while i < M::REGIONS.len() {
        let region = M::REGIONS[i];
        if str_eq(region.capability.key, <ConsoleCap as Capability>::KEY) {
            assert!(
                matches!(region.kind, Kind::Mmio),
                "the console is not an mmio region"
            );
            // The table says where the console is; the machine said which part answers there. A
            // window smaller than the part's register map is a build failure, not a truncated
            // write at runtime — and it is the part's own number, not one written here.
            assert!(
                region.size as usize >= <M::Console as ConsoleDevice>::BYTES,
                "the console region is smaller than the console part needs"
            );
            hal.region::<Console>(
                region.base.word() as usize,
                region.size as usize,
                requested_rights(region),
            );
        } else if str_eq(region.capability.key, <FramebufferCap as Capability>::KEY) {
            assert!(
                matches!(region.kind, Kind::Ram),
                "the framebuffer is not a ram region"
            );
            hal.region::<Screen>(
                region.base.word() as usize,
                region.size as usize,
                requested_rights(region),
            );
        } else if str_eq(region.capability.key, <TimerCap as Capability>::KEY) {
            assert!(
                matches!(region.kind, Kind::Mmio),
                "the timer is not an mmio region"
            );
            assert!(
                region.size as usize >= <M::Timer as TimerDevice>::BYTES,
                "the timer region is smaller than the timer part needs"
            );
            hal.region::<Timer>(
                region.base.word() as usize,
                region.size as usize,
                requested_rights(region),
            );
            hal.irq::<Timer>(irq_code::<M>("timer"));
        } else if str_eq(region.capability.key, <ExitCap as Capability>::KEY) {
            assert!(
                matches!(region.kind, Kind::Mmio),
                "the exit device is not an mmio region"
            );
            hal.region::<Exit>(
                region.base.word() as usize,
                region.size as usize,
                requested_rights(region),
            );
        }
        i += 1;
    }
}

/// The base and size of the region a capability answers in.
///
/// This is the `const fn` that turns a *table* into an *address*, and it is the only place that
/// happens. A machine's `computer()` calls it, so the image that runs on the board never restates
/// an address — which is how the wrong timer part got picked once: an image with its own constants
/// had nothing to disagree with.
const fn extent<M: Board>(key: &str) -> (usize, usize) {
    let mut i = 0;
    while i < M::REGIONS.len() {
        let region = M::REGIONS[i];
        if str_eq(region.capability.key, key) {
            return (region.base.word() as usize, region.size as usize);
        }
        i += 1;
    }
    panic!("the machine has no region with that capability")
}

/// The `Computer` this machine is, built from its own table.
///
/// One `impl` per machine because the parts differ and a trait method cannot be `const`: a
/// `Computer` cannot be assembled from nothing, only by a machine that knows what it has. The
/// window kinds are the parts' own — a console that only writes takes a write-only window, and a
/// fifo console that polls `FULL` needs to read.
impl Pocket {
    pub const unsafe fn computer() -> hal::Computer<
        <Self as Board>::Console,
        <Self as Board>::Input,
        <Self as Board>::Timer,
    > {
        let (console_base, console_size) = extent::<Self>("console");
        let (timer_base, timer_size) = extent::<Self>("timer");
        let (input_base, input_size) = extent::<Self>("input");
        hal::Computer {
            console: unsafe {
                hal::ByteConsole::from_window(hal::MmioWindow::from_address(
                    console_base,
                    console_size,
                ))
            },
            input: unsafe {
                hal::ButtonInput::from_window(hal::MmioWindow::from_address(input_base, input_size))
            },
            timer: unsafe {
                hal::TimerPort::from_mmio(hal::MmioWindow::from_address(timer_base, timer_size))
            },
            exit: None,
            irq_timer: irq_code::<Self>("timer"),
        }
    }
}

impl Hifive {
    /// The interrupt controller, from the table — the same pattern as `computer()`, because a
    /// machine is the only thing that knows where its controller is.
    pub const unsafe fn plic() -> hal::Plic<'static> {
        let (base, size) = extent::<Self>("plic");
        // SAFETY: the table's region is the machine's controller, and the caller owns the machine.
        unsafe { hal::Plic::from_window(hal::MmioWindow::from_address(base, size)) }
    }

    pub const unsafe fn computer() -> hal::Computer<
        <Self as Board>::Console,
        <Self as Board>::Input,
        <Self as Board>::Timer,
    > {
        let (uart, uart_size) = extent::<Self>("console");
        let (timer, timer_size) = extent::<Self>("timer");
        hal::Computer {
            // One region, two windows: the console and the input are the same UART.
            console: unsafe {
                hal::FifoConsole::from_window(hal::MmioWindow::from_address(uart, uart_size))
            },
            input: unsafe {
                hal::UartInput::from_window(hal::MmioWindow::from_address(uart, uart_size))
            },
            timer: unsafe {
                hal::ClintTimer::from_window(hal::MmioWindow::from_address(timer, timer_size))
            },
            exit: None,
            irq_timer: irq_code::<Self>("timer"),
        }
    }
}

impl QemuVirt {
    /// The same block the FU540 has, at a different address — so one driver reads both.
    pub const unsafe fn plic() -> hal::Plic<'static> {
        let (base, size) = extent::<Self>("plic");
        // SAFETY: as above.
        unsafe { hal::Plic::from_window(hal::MmioWindow::from_address(base, size)) }
    }

    pub const unsafe fn computer() -> hal::Computer<
        <Self as Board>::Console,
        <Self as Board>::Input,
        <Self as Board>::Timer,
    > {
        let (console, console_size) = extent::<Self>("console");
        let (timer, timer_size) = extent::<Self>("timer");
        hal::Computer {
            console: unsafe {
                hal::ByteConsole::from_window(hal::MmioWindow::from_address(console, console_size))
            },
            // The same window, the other direction — one 16550, two drivers.
            input: unsafe {
                hal::Ns16550Input::from_window(hal::MmioWindow::from_address(
                    console,
                    console_size,
                ))
            },
            timer: unsafe {
                hal::ClintTimer::from_window(hal::MmioWindow::from_address(timer, timer_size))
            },
            exit: None,
            irq_timer: irq_code::<Self>("timer"),
        }
    }
}

/// Return the table's requested rights unchanged; they do not create MMIO access permissions.
const fn requested_rights(region: Region) -> Rights {
    match region.rights {
        Some(rights) => rights,
        None => panic!("a kernel-bound region has no requested rights"),
    }
}

/// Code of the interrupt called `name`.
const fn irq_code<M: Board>(name: &str) -> u32 {
    let mut i = 0;
    while i < M::IRQS.len() {
        if str_eq(M::IRQS[i].name, name) {
            return M::IRQS[i].code();
        }
        i += 1;
    }
    panic!("the machine has no interrupt with that name")
}

impl Pocket {
    /// Bind every need the kernel has to the region that provides it.
    pub const fn bind(&self, hal: &mut Hal) {
        wire::<Self>(hal)
    }
}

/// The kernel's platform, wired and sealed at compile time.
///
/// Every device the kernel needs is bound here; `seal` refuses to produce a `Soc` with
/// a slot still empty, so a machine that forgets the console does not build.
pub const READY: Soc = {
    let mut hal = Hal::new();
    Pocket.bind(&mut hal);
    hal.seal()
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{irq, region, Clock, Irq, Kind, Machine, Region};
    use hal::protection::{pmp as pmp_backend, PolicyRequest, Region as PolicyRegion};
    use isa::pmp::{self as pmp_matcher, Access, Decision, Denial, Entry, Parameters, Privilege};

    fn pmp_policy(region: &Region) -> PolicyRequest<pmp_backend::Context> {
        PolicyRequest {
            region: PolicyRegion::new(region.base.get(), u64::from(region.size))
                .expect("Pocket regions fit the protection address space"),
            rights: region
                .rights
                .expect("Pocket regions declare requested rights"),
            context: pmp_backend::Context::MachineLocked,
        }
    }

    fn pmp_check(entries: &[Entry], access: Access, address: u64, size: u64) -> Decision {
        pmp_matcher::check(
            Parameters {
                physical_address_bits: pmp_matcher::PHYSICAL_ADDRESS_BITS as u8,
                grain: pmp_matcher::GRAIN,
            },
            entries,
            Privilege::Machine,
            access,
            address,
            size,
        )
        .expect("the generated Pocket PMP layout is valid")
    }

    #[test]
    fn the_platform_matches_the_table() {
        assert_eq!(
            READY,
            Soc {
                console: hal::Region {
                    base: 0x8000_0000,
                    size: 0x1000,
                    requested: Rights::new(false, true, false),
                },
                display: hal::Region {
                    base: 0x0000_2000,
                    size: 0x2000,
                    requested: Rights::new(false, true, false),
                },
                timer: hal::Region {
                    base: 0x8004_0000,
                    size: 0x1000,
                    requested: Rights::new(true, true, false),
                },
                irq_timer: 7,
                exit: Some(hal::Region {
                    base: 0x8000_1000,
                    size: 0x1000,
                    requested: Rights::new(false, true, false),
                })
            }
        );
    }

    #[test]
    fn pocket_pmp_preflight_rejects_the_exact_map_without_widening() {
        let policies: [PolicyRequest<pmp_backend::Context>; Pocket::REGIONS.len()] =
            core::array::from_fn(|index| pmp_policy(&Pocket::REGIONS[index]));

        assert_eq!(
            pmp_backend::encode(&policies, pmp_matcher::ENTRIES - 1, true),
            Err(pmp_backend::EncodeError::Rights)
        );

        let mut representable_regions = 0;
        let mut representable_entries = 0;
        let mut memory0_encodable = false;
        let mut dataram_encodable = false;
        let mut timer_encodable = false;
        let mut mailbox_encodable = false;
        let mut memory1_encodable = false;
        let mut input_encodable = false;
        let mut framebuffer_blocked = false;
        let mut console_blocked = false;
        let mut exit_blocked = false;
        for region in Pocket::REGIONS {
            let request = pmp_policy(region);
            match pmp_backend::encode(core::slice::from_ref(&request), pmp_matcher::ENTRIES, true) {
                Ok(layout) => {
                    representable_regions += 1;
                    representable_entries += layout.len;
                    assert_eq!(layout.len, 1, "{}", region.capability.key);
                    assert_eq!(layout.entries[0].cfg & 0x18, 0x18);
                    match region.name().as_str() {
                        "memory0" => memory0_encodable = true,
                        "dataram0" => dataram_encodable = true,
                        "timer0" => timer_encodable = true,
                        "mailbox0" => mailbox_encodable = true,
                        "memory1" => memory1_encodable = true,
                        // Read-only is `R` with `W` clear, which PMP spells without widening.
                        "input0" => input_encodable = true,
                        other => panic!("unexpected encodable Pocket region: {other}"),
                    }
                }
                Err(pmp_backend::EncodeError::Rights) => {
                    assert_eq!(request.rights, Rights::new(false, true, false));
                    match region.capability.key {
                        "framebuffer" => framebuffer_blocked = true,
                        "console" => console_blocked = true,
                        "exit" => exit_blocked = true,
                        other => panic!("unexpected unrepresentable policy: {other}"),
                    }

                    let widened = PolicyRequest {
                        rights: Rights::new(true, true, false),
                        ..request
                    };
                    let layout = pmp_backend::encode(
                        core::slice::from_ref(&widened),
                        pmp_matcher::ENTRIES,
                        true,
                    )
                    .expect("RW is encodable but is not the requested write-only policy");
                    assert_eq!(layout.entries[0].cfg & 0x07, 0x03);
                }
                Err(error) => panic!("unexpected Pocket PMP preflight error: {error:?}"),
            }
        }

        assert_eq!(representable_regions, 6);
        assert_eq!(representable_entries, 6);
        assert!(
            memory0_encodable && dataram_encodable && timer_encodable
                && mailbox_encodable && memory1_encodable && input_encodable
        );
        assert!(framebuffer_blocked && console_blocked && exit_blocked);

        let catchall = PolicyRequest {
            region: PolicyRegion::new(0, 1u64 << pmp_matcher::PHYSICAL_ADDRESS_BITS).unwrap(),
            rights: Rights::new(false, false, false),
            context: pmp_backend::Context::MachineLocked,
        };
        let layout =
            pmp_backend::encode(core::slice::from_ref(&catchall), pmp_matcher::ENTRIES, true)
                .unwrap();
        assert_eq!(layout.len, 1);
        assert_eq!(layout.entries[0].addr, 0x1fff_ffff);
        assert_eq!(
            pmp_check(&layout.entries, Access::Read, 0, 1),
            Decision::Deny(Denial::Permission)
        );
        assert_eq!(
            pmp_check(&layout.entries, Access::Write, u64::from(u32::MAX), 1),
            Decision::Deny(Denial::Permission)
        );
    }

    #[test]
    fn pocket_code_data_stack_and_timer_subset_match_before_a_low_priority_catchall() {
        let code_region = Pocket::REGIONS
            .iter()
            .find(|region| region.base.get() == u64::from(crate::MEMORY0_BASE))
            .expect("the kernel image starts in MEMORY0");
        let data_region = Pocket::REGIONS
            .iter()
            .find(|region| region.capability.key == "dataram")
            .expect("the kernel data and stack have their own RAM");
        let timer_region = Pocket::REGIONS
            .iter()
            .find(|region| region.capability.key == "timer")
            .expect("the Pocket map has a timer");
        let code = pmp_policy(code_region);
        let data = pmp_policy(data_region);
        let timer = pmp_policy(timer_region);
        assert_eq!(code.rights, Rights::new(true, false, true));
        assert_eq!(data.rights, Rights::new(true, true, false));
        assert!(code.region.end() <= u128::from(data.region.base()));
        let catchall = PolicyRequest {
            region: PolicyRegion::new(0, 1u64 << pmp_matcher::PHYSICAL_ADDRESS_BITS).unwrap(),
            rights: Rights::new(false, false, false),
            context: pmp_backend::Context::MachineLocked,
        };
        let code_entry =
            pmp_backend::encode(core::slice::from_ref(&code), pmp_matcher::ENTRIES, true)
                .unwrap()
                .entries[0];
        let data_entry =
            pmp_backend::encode(core::slice::from_ref(&data), pmp_matcher::ENTRIES, true)
                .unwrap()
                .entries[0];
        let timer_entry =
            pmp_backend::encode(core::slice::from_ref(&timer), pmp_matcher::ENTRIES, true)
                .unwrap()
                .entries[0];
        let catchall_entry =
            pmp_backend::encode(core::slice::from_ref(&catchall), pmp_matcher::ENTRIES, true)
                .unwrap()
                .entries[0];

        let mut entries = [Entry::OFF; pmp_matcher::ENTRIES];
        entries[0] = code_entry;
        entries[1] = data_entry;
        entries[2] = timer_entry;
        entries[pmp_matcher::ENTRIES - 1] = catchall_entry;

        let code_base = code.region.base();
        let code_end = code.region.end() as u64;
        let data_base = data.region.base();
        let data_end = data.region.end() as u64;
        let stack_bottom = data_end - u64::from(crate::machine::KERNEL_STACK_RESERVE);
        assert!(stack_bottom >= data_base);
        for address in [code_base, code_end - 4] {
            assert_eq!(
                pmp_check(&entries, Access::Execute, address, 4),
                Decision::Allow
            );
            assert_eq!(
                pmp_check(&entries, Access::Read, address, 4),
                Decision::Allow
            );
            assert_eq!(
                pmp_check(&entries, Access::Write, address, 4),
                Decision::Deny(Denial::Permission)
            );
        }
        for address in [data_base, stack_bottom, data_end - 4] {
            assert_eq!(
                pmp_check(&entries, Access::Read, address, 4),
                Decision::Allow
            );
            assert_eq!(
                pmp_check(&entries, Access::Write, address, 4),
                Decision::Allow
            );
            assert_eq!(
                pmp_check(&entries, Access::Execute, address, 4),
                Decision::Deny(Denial::Permission)
            );
        }
        for (access, end) in [(Access::Execute, code_end), (Access::Write, data_end)] {
            assert_eq!(
                pmp_check(&entries, access, end - 2, 4),
                Decision::Deny(Denial::PartialMatch)
            );
        }

        let timer_base = timer.region.base();
        for (access, address) in [
            (Access::Read, timer_base + u64::from(crate::TIMER0_MTIME)),
            (
                Access::Read,
                timer_base + u64::from(crate::TIMER0_MTIME) + 4,
            ),
            (
                Access::Write,
                timer_base + u64::from(crate::TIMER0_MTIMECMP),
            ),
            (
                Access::Write,
                timer_base + u64::from(crate::TIMER0_MTIMECMP) + 4,
            ),
        ] {
            assert_eq!(pmp_check(&entries, access, address, 4), Decision::Allow);
        }

        let gap = 0x8002_0000;
        assert!(!Pocket::REGIONS.iter().any(|region| {
            u128::from(region.base.get()) <= u128::from(gap)
                && u128::from(gap) < u128::from(region.base.get()) + u128::from(region.size)
        }));
        assert_eq!(
            pmp_check(&entries, Access::Read, gap, 4),
            Decision::Deny(Denial::Permission)
        );

        let mut no_catchall = entries;
        no_catchall[pmp_matcher::ENTRIES - 1] = Entry::OFF;
        assert_eq!(
            pmp_check(&no_catchall, Access::Read, gap, 4),
            Decision::Allow
        );

        let mut catchall_first = entries;
        catchall_first[0] = catchall_entry;
        catchall_first[pmp_matcher::ENTRIES - 1] = code_entry;
        assert_eq!(
            pmp_check(&catchall_first, Access::Execute, code_base, 4),
            Decision::Deny(Denial::Permission)
        );
        assert_eq!(
            pmp_check(&catchall_first, Access::Write, data_end - 4, 4),
            Decision::Deny(Denial::Permission)
        );
    }

    /// A second machine, to prove the wiring is a function of the table and not of `Pocket`.
    struct Tiny;

    impl Machine for Tiny {
        type Shape = crate::Riscv<32>;

        // A wiring fixture: the table is the point, and it has no ISA of its own.
        const ISA: Option<crate::Isa> = None;
        const TARGET: Option<&'static str> = None;
    }

    impl Board for Tiny {
        const NAME: &'static str = "tiny";
        const DOC: &'static str = "";
        const TABLE: crate::cap::Table = crate::cap::Table::new();
        const REGIONS: &'static [Region] = &[
            region("console")
                .at(0x1000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(false, true, false)),
            region("framebuffer")
                .at(0x8000)
                .size(0x2000)
                .kind(Kind::Ram)
                .rights(crate::Rights::new(false, true, false)),
            region("timer")
                .at(0x2000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(true, true, false)),
            region("exit")
                .at(0x3000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(false, true, false)),
        ];
        const IRQS: &'static [Irq] = &[irq("timer").cause(crate::machine::Cause::new(2))];
        const CLOCKS: &'static [&'static Clock<'static>] = &[];
        // Synthetic: no hardware, so it borrows the Pocket's parts.
        type Console = hal::ByteConsole<'static>;
        type Timer = hal::TimerPort<'static>;
        type Input = hal::NoInput;
    }

    #[test]
    fn another_machine_wires_the_same_way() {
        let mut hal = Hal::new();
        wire::<Tiny>(&mut hal);
        let platform = hal.seal();
        assert_eq!(platform.console.base, 0x1000);
        assert_eq!(platform.display.base, 0x8000);
        assert_eq!(platform.timer.base, 0x2000);
        assert_eq!(platform.irq_timer, 2);
        assert_eq!(platform.exit.unwrap().base, 0x3000);
    }

    /// ...and a device the wiring has never heard of does not.
    struct Undriven;

    impl Machine for Undriven {
        type Shape = crate::Riscv<32>;

        // A wiring fixture: the table is the point, and it has no ISA of its own.
        const ISA: Option<crate::Isa> = None;
        const TARGET: Option<&'static str> = None;
    }

    impl Board for Undriven {
        const NAME: &'static str = "undriven";
        const DOC: &'static str = "";
        const TABLE: crate::cap::Table = crate::cap::Table::new();
        const REGIONS: &'static [Region] = &[
            region("console")
                .at(0x1000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(false, true, false)),
            region("framebuffer")
                .at(0x8000)
                .size(0x2000)
                .kind(Kind::Ram)
                .rights(crate::Rights::new(false, true, false)),
            region("timer")
                .at(0x2000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(true, true, false)),
            region("mailbox")
                .at(0x3000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(true, true, false))
                .device("mailbox::mailbox"),
            region("exit")
                .at(0x4000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(false, true, false)),
        ];
        const IRQS: &'static [Irq] = &[irq("timer").cause(crate::machine::Cause::new(2))];
        const CLOCKS: &'static [&'static Clock<'static>] = &[];
        // Synthetic: no hardware, so it borrows the Pocket's parts.
        type Console = hal::ByteConsole<'static>;
        type Timer = hal::TimerPort<'static>;
        type Input = hal::NoInput;
    }

    /// A machine may offer more than the kernel asks for: the bus still answers for the
    /// mailbox, the HAL simply has no slot for it.
    #[test]
    fn extra_devices_are_not_an_error() {
        let mut hal = Hal::new();
        wire::<Undriven>(&mut hal);
        hal.seal();
    }
}
