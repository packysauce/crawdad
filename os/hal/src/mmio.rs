//! Permission-typed, bounded access to mapped MMIO.
//!
//! A window is not proof that its address is mapped. Only the unsafe constructor can create one;
//! the caller must uphold its mapping and device contract for the whole window lifetime.
//!
//! Read-only permissions do not provide writes:
//!
//! ```compile_fail
//! use core::ptr::NonNull;
//! use hal::mmio::{MmioWindow, ReadOnly};
//!
//! let window = unsafe {
//!     MmioWindow::<ReadOnly>::from_raw_parts(NonNull::dangling(), 4)
//! }.unwrap();
//! let mut register = unsafe { window.register::<u32, ReadOnly>(0) }.unwrap();
//! register.write(1);
//! ```
//!
//! Write-only permissions do not provide reads:
//!
//! ```compile_fail
//! use core::ptr::NonNull;
//! use hal::mmio::{MmioWindow, WriteOnly};
//!
//! let window = unsafe {
//!     MmioWindow::<WriteOnly>::from_raw_parts(NonNull::dangling(), 4)
//! }.unwrap();
//! let register = unsafe { window.register::<u32, WriteOnly>(0) }.unwrap();
//! register.read();
//! ```
//!
//! A register cannot receive rights that exceed its window:
//!
//! ```compile_fail
//! use core::ptr::NonNull;
//! use hal::mmio::{MmioWindow, ReadOnly, WriteOnly};
//!
//! let window = unsafe {
//!     MmioWindow::<ReadOnly>::from_raw_parts(NonNull::dangling(), 4)
//! }.unwrap();
//! unsafe { window.register::<u32, WriteOnly>(0) }.unwrap();
//! ```
//!
//! Establishing a device register contract is unsafe:
//!
//! ```compile_fail
//! use core::ptr::NonNull;
//! use hal::mmio::{MmioWindow, ReadOnly};
//!
//! let window = unsafe {
//!     MmioWindow::<ReadOnly>::from_raw_parts(NonNull::dangling(), 4)
//! }.unwrap();
//! window.register::<u32, ReadOnly>(0).unwrap();
//! ```

use core::{cell::UnsafeCell, marker::PhantomData, mem::align_of, ptr::NonNull};

mod permission {
    pub trait Sealed {}
}

/// Permission type that permits volatile reads.
pub trait Readable: permission::Sealed {}

/// Permission type that permits volatile writes.
pub trait Writable: permission::Sealed {}

/// Rights available to a register, bounded by the containing window's rights.
pub trait Allows<A: permission::Sealed>: permission::Sealed {}

/// A window that permits only volatile reads.
pub struct ReadOnly;

/// A window that permits only volatile writes.
pub struct WriteOnly;

/// A window that permits both volatile reads and writes.
pub struct ReadWrite;

impl permission::Sealed for ReadOnly {}
impl permission::Sealed for WriteOnly {}
impl permission::Sealed for ReadWrite {}
impl Readable for ReadOnly {}
impl Readable for ReadWrite {}
impl Writable for WriteOnly {}
impl Writable for ReadWrite {}
impl Allows<ReadOnly> for ReadOnly {}
impl Allows<ReadOnly> for ReadWrite {}
impl Allows<WriteOnly> for WriteOnly {}
impl Allows<WriteOnly> for ReadWrite {}
impl Allows<ReadWrite> for ReadWrite {}

mod value {
    pub trait Sealed: Copy {
        const WIDTH: usize;

        unsafe fn read_volatile(pointer: *const Self) -> Self;
        unsafe fn write_volatile(pointer: *mut Self, value: Self);
    }

    macro_rules! impl_value {
        ($($ty:ty),+ $(,)?) => {
            $(
                impl Sealed for $ty {
                    const WIDTH: usize = core::mem::size_of::<$ty>();

                    unsafe fn read_volatile(pointer: *const Self) -> Self {
                        core::ptr::read_volatile(pointer)
                    }

                    unsafe fn write_volatile(pointer: *mut Self, value: Self) {
                        core::ptr::write_volatile(pointer, value)
                    }
                }
            )+
        };
    }

    impl_value!(u8, u16, u32, u64);
}

/// A supported, fixed-width MMIO value (`u8`, `u16`, `u32`, or `u64`).
///
/// This trait is sealed so access widths cannot be customized by downstream crates.
pub trait MmioValue: value::Sealed {}
impl<T: value::Sealed> MmioValue for T {}

/// Failure while validating an MMIO window or register range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MmioError {
    AddressOverflow,
    OffsetOverflow,
    OutOfBounds,
    Misaligned { address: usize, alignment: usize },
}

/// A bounded view of a mapped MMIO region with a compile-time access permission.
///
/// Creating a window is unsafe because its address is not validated against a machine's memory
/// map. See [`MmioWindow::from_raw_parts`] for the full contract.
pub struct MmioWindow<'a, P> {
    base: NonNull<u8>,
    len: usize,
    _borrow: PhantomData<(&'a UnsafeCell<[u8]>, P)>,
}

impl<'a, P> MmioWindow<'a, P> {
    /// Create a static-platform window from a machine address.
    ///
    /// This constructor is crate-private so raw integer addresses are only converted at the
    /// platform binding boundary.
    ///
    /// # Safety
    ///
    /// `base..base + len` must be a non-null, live mapping for the entire lifetime `'a`, and the
    /// caller must uphold the target's MMIO mapping and exclusivity requirements.
    /// # Here be page tables
    ///
    /// `base` is **physical** and must be directly addressable by the core *now*. A machine with
    /// paging can only satisfy that while the window is identity-mapped, and the first driver such a
    /// machine needs is the one that makes it true, not one that uses it.
    /// # Safety
    ///
    /// The range must be a live, exclusively-owned mapping of the device for as long as the window
    /// exists. This is `pub` because a *machine* lives outside this crate and is the only thing
    /// that knows the address: the table is its, and a window is how a driver reaches it.
    pub const unsafe fn from_address(base: usize, len: usize) -> Self {
        assert!(base != 0, "MMIO windows cannot start at the null address");
        assert!(
            base.checked_add(len).is_some(),
            "MMIO window address overflow"
        );
        Self {
            base: unsafe { NonNull::new_unchecked(base as *mut u8) },
            len,
            _borrow: PhantomData,
        }
    }

    /// Create a bounded window over a platform-provided MMIO mapping.
    ///
    /// # Safety
    ///
    /// `base..base + len` must be a live mapping of the intended device for the entire lifetime
    /// `'a`. These requirements apply when this function returns `Ok`; an `Err` creates no window
    /// and performs no access through `base`. The mapping must remain at this address, and `base`
    /// must be a pointer valid for volatile accesses under the target's MMIO mapping model; an
    /// integer-to-pointer cast alone does not establish that validity. No conflicting CPU-side
    /// access may race with accesses through this window, including through another window. The
    /// range must not be accessed through ordinary Rust references while this window is live;
    /// device-side changes must follow the platform's MMIO semantics.
    ///
    /// This constructor checks address arithmetic only. It cannot establish that an address is
    /// mapped or that a device responds there. Each usable register must be established separately
    /// with the unsafe [`MmioWindow::register`] constructor.
    pub unsafe fn from_raw_parts(base: NonNull<u8>, len: usize) -> Result<Self, MmioError> {
        (base.as_ptr() as usize)
            .checked_add(len)
            .ok_or(MmioError::AddressOverflow)?;

        Ok(Self {
            base,
            len,
            _borrow: PhantomData,
        })
    }

    /// Validate and create a typed register view at a byte offset into this window.
    ///
    /// # Safety
    ///
    /// These requirements apply if this function returns `Ok`; on `Err`, no register access is
    /// performed. The device must define a register at this exact offset and support every safe
    /// operation provided by `A` at the width and natural alignment of `T` for as long as the
    /// returned handle is live. The caller must ensure any read/write side effects and every
    /// operation sequence permitted by the handle are valid for that register. Window rights
    /// still cap `A`; this contract is specific to this register and does not establish validity
    /// for other offsets or rights.
    pub unsafe fn register<T: MmioValue, A: permission::Sealed>(
        &self,
        offset: usize,
    ) -> Result<Register<'_, T, A>, MmioError>
    where
        P: Allows<A>,
    {
        let end = offset
            .checked_add(T::WIDTH)
            .ok_or(MmioError::OffsetOverflow)?;
        if end > self.len {
            return Err(MmioError::OutOfBounds);
        }

        let address = (self.base.as_ptr() as usize)
            .checked_add(offset)
            .ok_or(MmioError::AddressOverflow)?;
        let alignment = align_of::<T>();
        if address % alignment != 0 {
            return Err(MmioError::Misaligned { address, alignment });
        }

        let pointer = self.base.as_ptr().wrapping_add(offset).cast::<T>();
        let pointer = NonNull::new(pointer).ok_or(MmioError::AddressOverflow)?;
        Ok(Register {
            pointer,
            _borrow: PhantomData,
            _permission: PhantomData,
        })
    }
}

/// A validated, fixed-width register view borrowed from an MMIO window.
///
/// It does not implement `Deref`; register accesses remain explicit volatile transactions.
pub struct Register<'a, T, P> {
    pointer: NonNull<T>,
    _borrow: PhantomData<&'a UnsafeCell<T>>,
    _permission: PhantomData<P>,
}

impl<T: MmioValue, P: Readable> Register<'_, T, P> {
    /// Perform one volatile read of this register.
    ///
    /// A read may have device-defined side effects. Volatile access does not make the operation
    /// atomic or provide synchronization with other CPUs or devices.
    pub fn read(&self) -> T {
        unsafe { <T as value::Sealed>::read_volatile(self.pointer.as_ptr()) }
    }
}

impl<T: MmioValue, P: Writable> Register<'_, T, P> {
    /// Perform one volatile write of this register.
    ///
    /// A write may have device-defined side effects. Volatile access does not make the operation
    /// atomic or provide synchronization with other CPUs or devices.
    pub fn write(&mut self, value: T) {
        unsafe { <T as value::Sealed>::write_volatile(self.pointer.as_ptr(), value) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr::NonNull;

    #[test]
    fn typed_register_round_trips_through_volatile_access() {
        let mut words = [0u32; 2];
        let base = NonNull::new(words.as_mut_ptr().cast()).unwrap();
        let window = unsafe {
            MmioWindow::<ReadWrite>::from_raw_parts(base, core::mem::size_of_val(&words))
        }
        .unwrap();
        // SAFETY: the live backing array supports a u32 volatile read and write.
        let mut register =
            unsafe { window.register::<u32, ReadWrite>(core::mem::size_of::<u32>()) }.unwrap();

        register.write(0x1234_5678);

        assert_eq!(register.read(), 0x1234_5678);
    }

    #[test]
    fn read_write_window_can_narrow_permissions_per_register() {
        let mut words = [0x1234_5678u32, 0];
        let base = NonNull::new(words.as_mut_ptr().cast()).unwrap();
        let window = unsafe {
            MmioWindow::<ReadWrite>::from_raw_parts(base, core::mem::size_of_val(&words))
        }
        .unwrap();
        // SAFETY: the live backing array models one readable status and one writable command.
        let status: Register<'_, u32, ReadOnly> =
            unsafe { window.register::<u32, ReadOnly>(0) }.unwrap();
        let mut command: Register<'_, u32, WriteOnly> =
            unsafe { window.register::<u32, WriteOnly>(core::mem::size_of::<u32>()) }.unwrap();

        assert_eq!(status.read(), 0x1234_5678);
        command.write(0x8765_4321);
    }

    #[test]
    fn supported_register_widths_round_trip_at_their_offsets() {
        let mut words = [0u64; 2];
        let base = NonNull::new(words.as_mut_ptr().cast()).unwrap();
        let window = unsafe {
            MmioWindow::<ReadWrite>::from_raw_parts(base, core::mem::size_of_val(&words))
        }
        .unwrap();
        // SAFETY: the live backing array supports these aligned volatile accesses at every width.
        let mut byte = unsafe { window.register::<u8, ReadWrite>(0) }.unwrap();
        let mut half = unsafe { window.register::<u16, ReadWrite>(2) }.unwrap();
        let mut word = unsafe { window.register::<u32, ReadWrite>(4) }.unwrap();
        let mut double = unsafe { window.register::<u64, ReadWrite>(8) }.unwrap();

        byte.write(0x12);
        half.write(0x3456);
        word.write(0x789a_bcde);
        double.write(0x0123_4567_89ab_cdef);

        assert_eq!(byte.read(), 0x12);
        assert_eq!(half.read(), 0x3456);
        assert_eq!(word.read(), 0x789a_bcde);
        assert_eq!(double.read(), 0x0123_4567_89ab_cdef);
    }

    #[test]
    fn register_rejects_ranges_outside_the_window() {
        let mut word = 0u32;
        let base = NonNull::new((&mut word as *mut u32).cast()).unwrap();
        let window =
            unsafe { MmioWindow::<ReadWrite>::from_raw_parts(base, core::mem::size_of::<u32>()) }
                .unwrap();

        assert!(matches!(
            unsafe { window.register::<u32, ReadWrite>(core::mem::size_of::<u32>()) },
            Err(MmioError::OutOfBounds)
        ));
    }

    #[test]
    fn register_rejects_offset_overflow() {
        let mut word = 0u32;
        let base = NonNull::new((&mut word as *mut u32).cast()).unwrap();
        let window =
            unsafe { MmioWindow::<ReadWrite>::from_raw_parts(base, core::mem::size_of::<u32>()) }
                .unwrap();

        assert!(matches!(
            unsafe { window.register::<u32, ReadWrite>(usize::MAX) },
            Err(MmioError::OffsetOverflow)
        ));
    }

    #[test]
    fn register_rejects_misaligned_addresses() {
        let mut words = [0u32; 3];
        let base = NonNull::new(unsafe { words.as_mut_ptr().cast::<u8>().add(1) }).unwrap();
        let len = core::mem::size_of_val(&words) - 1;
        let window = unsafe { MmioWindow::<ReadWrite>::from_raw_parts(base, len) }.unwrap();

        assert!(matches!(
            unsafe { window.register::<u32, ReadWrite>(0) },
            Err(MmioError::Misaligned { .. })
        ));
    }

    #[test]
    fn window_rejects_address_range_overflow() {
        let base = NonNull::new(usize::MAX as *mut u8).unwrap();

        assert!(matches!(
            unsafe { MmioWindow::<ReadWrite>::from_raw_parts(base, 1) },
            Err(MmioError::AddressOverflow)
        ));
    }
}
