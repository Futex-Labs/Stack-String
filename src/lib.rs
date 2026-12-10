#![allow(incomplete_features)]
#![cfg_attr(
    feature = "nightly",
    feature(gca_min_const_items, gca_const_items, generic_const_items, doc_cfg)
)]
#![no_std]

//!# Sstr: a stack allocated utf-8 string
//! Str derives traits such as Display, DeRef<target = str>, TryFrom<&str>, TryFrom<&[[u8]]>, & Eq.
//! This implementation avoids the usage of null terminators like in C's strings.
//! Instead, an extra usize is stored along with the byte array storing the underlying bytes.
//! It is responsible for tracking the size of the string's bytes inside the buffer.
//! Users must specify the size of the buffer responsible for storing Str's bytes.
//! Strs of different sizes aren't considered to be the same type!
//!
//! # Example Usage
//!
//! ```rust
//!     
//! use sstr::Str;
//!
//! let my_string: Str<12> = Str::new("Hello World!");
//! let string: &str = "Hello World!";
//! assert_eq!(&*my_string, string);
//!
//! #[cfg(feature = "nightly")]
//! {
//!     let str0: Str<8> = Str::new("hello");
//!     let str1: Str<16> = Str::new(" world!");
//!     let new = str0.concat_str(&str1);
//!     assert_eq!(*new, *"hello world!");
//!     assert_eq!(new.buffer_size(), 24);
//! }
//!
//! let mut str: Str<4> = Str::new("top");
//! let str1: Str<4> = Str::new("kek");
//! str.overwrite(&str1);
//! assert_eq!(str, str1);
//!
//! let mut str: Str<10> = Str::new("bottom");
//! let str1: Str<4> = Str::new(" kek");
//! str.try_append_str(&str1).expect("buffer too small");
//! assert_eq!(str, Str::new("bottom kek"));
//!
//! let mut str: Str<2> = Str::empty();
//! str.try_push('h').expect("buffer too small");
//! str.try_push('i').expect("buffer too small");
//! assert_eq!(str.as_str(), "hi");
//!
//! ```

use core::{
    error::Error,
    fmt::{Debug, Display},
    hash::Hash,
    ops::Deref,
    str::{Chars, FromStr, Utf8Error},
};

#[cfg(feature = "nightly")]
mod nightly;
#[cfg(feature = "nightly")]
pub use nightly::CONCAT_SIZE;

#[derive(Clone, Copy, Eq)]
pub struct Str<const SIZE: usize>([u8; SIZE], usize);

impl<const SIZE: usize> PartialEq for Str<SIZE> {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl<const SIZE: usize> Debug for Str<SIZE> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple(self.as_str()).finish()
    }
}

impl<const SIZE: usize> Hash for Str<SIZE> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.as_str().hash(state)
    }
}

impl<const SIZE: usize> Default for Str<SIZE> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<const SIZE: usize> Str<SIZE> {
    /// Our bread and butter: &str to interface with the world.
    pub fn as_str(&self) -> &str {
        unsafe { str::from_utf8_unchecked(self.0.get_unchecked(..self.1)) }
    }

    /// Returns the length of the buffer which the string is stored in.
    pub const fn buffer_size(&self) -> usize {
        SIZE
    }

    /// Returns the length of the underlying string slice.
    pub const fn len(&self) -> usize {
        self.1
    }

    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Creates an iterator over the underlying buffer's string slice
    pub fn chars(&self) -> Chars<'_> {
        self.as_str().chars()
    }

    /// Creates a new, stack allocated Str from a string slice.
    /// Panics if the size of the string is smaller than the buffer.
    /// If you wish to handle the error, use FromStr's implementation instead.
    pub fn new(val: &str) -> Str<SIZE> {
        let mut buf = [0u8; SIZE];
        let inner = &mut buf[..val.len()];
        inner.copy_from_slice(val.as_bytes());
        Self(buf, val.len())
    }

    /// Creates a new, stack allocated Str from a string slice.
    ///
    /// # Safety
    ///
    /// Undefined behavior if the length of `val` is greater than `SIZE`.
    pub unsafe fn new_unchecked(val: &str) -> Str<SIZE> {
        let mut buf = [0u8; SIZE];
        let inner = unsafe { buf.get_unchecked_mut(..val.len()) };
        inner.copy_from_slice(val.as_bytes());
        Self(buf, val.len())
    }

    /// Attempts to create a new Str from a slice of bytes.
    ///
    /// # Safety
    ///
    /// Undefined behavior if `bytes` is not valid UTF-8 or if `bytes.len() > SIZE`.
    pub unsafe fn from_bytes_unchecked(bytes: &[u8]) -> Str<SIZE> {
        let mut buf = [0u8; SIZE];
        let inner = unsafe { buf.get_unchecked_mut(..bytes.len()) };
        inner.copy_from_slice(bytes);
        Str(buf, bytes.len())
    }

    /// Attempts to create a new Str from a slice of bytes.
    /// Error conditions:
    ///     1) Byte slice is smaller than the buffer size.
    ///     2) Fails UTF-8 validation.
    pub fn try_from_bytes(bytes: &[u8]) -> Result<Str<SIZE>, StrErr> {
        str::from_utf8(bytes).map_err(StrErr::Utf8Error)?;
        let mut buf = [0u8; SIZE];
        let inner = buf.get_mut(..bytes.len()).ok_or(StrErr::MismatchedLength(MismatchedLengthDetails {
                bytes_read_size: bytes.len(),
                expected_size: SIZE,
            })
        )?;
        inner.copy_from_slice(bytes);
        Ok(Str(buf, bytes.len()))
    }

    pub const fn empty() -> Self {
        Self([0u8; SIZE], 0)
    }

    /// Overwrites str.len() data in the existing buffer, regardless of the string slice size.
    /// Returns the old str from the allocation.
    pub fn try_overwrite(&mut self, str: &str) -> Result<Str<SIZE>, StrErr> {
        let mut buf = [0u8; SIZE];
        let inner = buf.get_mut(..str.len()).ok_or(StrErr::InsufficientSpace)?;
        inner.copy_from_slice(str.as_bytes());
        core::mem::swap(&mut buf, &mut self.0);
        let old_len = core::mem::replace(&mut self.1, str.len());
        Ok(Str(buf, old_len))
    }

    /// Overwrites data in the existing buffer, regardless of the string slice size.
    /// Returns the old str from the stack allocation.
    pub fn overwrite(&mut self, str: &str) -> Str<SIZE> {
        let mut buf = [0u8; SIZE];
        let inner = &mut buf[..str.len()];
        inner.copy_from_slice(str.as_bytes());
        core::mem::swap(&mut buf, &mut self.0);
        let old_len = core::mem::replace(&mut self.1, str.len());
        Str(buf, old_len)
    }

    /// Takes an existing Str from a stack allocation, leaving Str::default() behind.
    pub fn take(&mut self) -> Str<SIZE> {
        let mut default = Str::<SIZE>::default();
        core::mem::swap(&mut default, self);
        default
    }

    /// Writes to a Str buffer. Panics if the string slice is not equal in size to the buffer.
    pub const fn write_exact(&mut self, str: &str) {
        self.0.copy_from_slice(str.as_bytes());
        self.1 = SIZE;
    }

    /// Writes Str to buffer. Guaranteed to not panic because type safety.
    /// WARNING: you might overwrite only part of existing data if the new data's string slice is
    /// smaller than the string slice in the other buffer.
    /// Example: overwriting b"larger_amount_of_data" with b"smol_data" would result in b"smol_dataount_of_data"
    pub fn write(&mut self, str: &Str<SIZE>) {
        *self = *str;
    }

    /// Push a char onto the inner buffer of Str. Returns a result in case
    /// there is no room left in the buffer.
    pub fn try_push(&mut self, char: char) -> Result<(), StrErr> {
        let len = char.len_utf8();
        if SIZE - self.1 < len {
            Err(StrErr::InsufficientSpace)?
        }
        unsafe { char.encode_utf8(self.0.get_unchecked_mut(self.1..self.1 + len)) };
        self.1 += len;
        Ok(())
    }

    /// Push a char onto the inner buffer of Str.
    ///
    /// # Safety
    ///
    /// Undefined behavior if `self.len() + char.len_utf8() > SIZE`.
    pub unsafe fn push_unchecked(&mut self, char: char) {
        let len = char.len_utf8();                                       
        let dst = unsafe { self.0.get_unchecked_mut(self.1..self.1 + len) };
        char.encode_utf8(dst);
        self.1 += len;       
    }

    /// Attempt to append the contents of a &str to an existing Str buffer.
    /// Errors out if there is insufficient room in the buffer (instead of truncating).
    pub fn try_append_str(&mut self, bytes: &str) -> Result<(), StrErr> {
        let buf = self.0.get_mut(self.1..self.1 + bytes.len()).ok_or(StrErr::InsufficientSpace)?;
        buf.copy_from_slice(bytes.as_bytes());
        self.1 += bytes.len();
        Ok(())
    }


    /// Allocates a new Str buffer on the stack where the alloc size is equal to the sum of both Str stack alloc sizes.
    /// This function ignores unused bytes in the buffer.
    #[cfg(feature = "nightly")]
    pub fn concat_str<const OTHER_SIZE: usize>(
        &self,
        other: &Str<OTHER_SIZE>,
    ) -> Str<core::gca!(CONCAT_SIZE::<SIZE, OTHER_SIZE>)> {
        let mut buf = [0u8; core::gca!(CONCAT_SIZE::<SIZE, OTHER_SIZE>)];
        let (left, right) = unsafe { buf.split_at_mut_unchecked(self.1) };
        let right = unsafe { right.get_unchecked_mut(..other.1) };
        let s1 = unsafe { self.0.get_unchecked(0..self.1) };
        let s2 = unsafe { other.0.get_unchecked(0..other.1) };
        left.copy_from_slice(s1);
        right.copy_from_slice(s2);
        Str(buf, self.1 + other.1)
    }
}

impl<const SIZE: usize> AsMut<str> for Str<SIZE> {
    fn as_mut(&mut self) -> &mut str {
        unsafe { str::from_utf8_unchecked_mut(self.0.get_unchecked_mut(..self.1)) }
    }
}

impl<const SIZE: usize> TryFrom<&[u8]> for Str<SIZE> {
    type Error = StrErr;

    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        Str::try_from_bytes(value)
    }
}

#[cfg(any(
    feature = "sqlx-postgres",
    feature = "sqlx-mysql",
    feature = "sqlx-sqlite"
))]
mod sqlx_integration {
    use crate::{FromStr, Str};
    use sqlx::{Database, Decode, Encode, Type};

    macro_rules! db_type {
        ($($t:ty),+) => {
           $(
                impl<const SIZE: usize> Type<$t> for Str<SIZE> {
                    fn type_info() -> <$t as Database>::TypeInfo {
                        <str as Type<$t>>::type_info()
                    }
                }

                impl<'q, const SIZE: usize> Encode<'q, $t> for Str<SIZE>
                where
                    for<'a> &'a str: Encode<'q, $t>,
                {
                    fn encode_by_ref(
                        &self,
                        buf: &mut <$t as Database>::ArgumentBuffer,
                    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
                        <&str as Encode<$t>>::encode(self.as_str(), buf)
                    }
                }

                impl <'q, const SIZE: usize> Decode<'q, $t> for Str<SIZE> {
                    fn decode(value: <$t as Database>::ValueRef<'q>) -> Result<Self, sqlx::error::BoxDynError> {
                        let decoded: &str = <&str as Decode<'q, $t>>::decode(value)?;
                        Ok(Str::<SIZE>::from_str(decoded)?)
                    }
                }
           )+
        };
    }

    #[cfg(feature = "sqlx-mysql")]
    mod sqlx_mysql {
        use super::*;
        use sqlx::MySql;
        db_type! { MySql }
    }

    #[cfg(feature = "sqlx-postgres")]
    mod sqlx_postgres {
        use super::*;
        use sqlx::Postgres;
        db_type! { Postgres }
    }

    #[cfg(feature = "sqlx-sqlite")]
    mod sqlx_sqlite {
        use super::*;
        use sqlx::Sqlite;
        db_type! { Sqlite }
    }
}

#[cfg(feature = "serde")]
mod serde_integration {
    use crate::{MismatchedLengthDetails, Str};
    use serde::{
        Deserialize, Serialize,
        de::{Expected, Visitor},
    };
    impl<const SIZE: usize> Serialize for Str<SIZE> {
        fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            serializer.serialize_str(self.as_str())
        }
    }

    impl<'de, const SIZE: usize> Deserialize<'de> for Str<SIZE> {
        fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            deserializer.deserialize_str(StrVisitor)
        }
    }

    pub struct StrVisitor<const SIZE: usize>;

    impl<const SIZE: usize> Visitor<'_> for StrVisitor<SIZE> {
        type Value = Str<SIZE>;

        fn expecting(&self, formatter: &mut core::fmt::Formatter) -> core::fmt::Result {
            write!(formatter, "A string of length less than or equal to {SIZE}")
        }

        fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
            value.parse().map_err(serde::de::Error::custom)
        }

        fn visit_bytes<E: serde::de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
            Str::<SIZE>::try_from_bytes(value).map_err(serde::de::Error::custom)
        }
    }

    impl Expected for MismatchedLengthDetails {
        fn fmt(&self, formatter: &mut core::fmt::Formatter) -> core::fmt::Result {
            write!(
                formatter,
                "String is guaranteed to be {} bytes, read {} bytes.",
                self.expected_size, self.bytes_read_size
            )
        }
    }
}

impl<const SIZE: usize> FromStr for Str<SIZE> {
    type Err = StrErr;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.len() > SIZE {
            Err(StrErr::MismatchedLength(MismatchedLengthDetails {
                bytes_read_size: s.len(),
                expected_size: SIZE,
            }))?
        }
        let mut buf = [0u8; SIZE];
        let inner = &mut buf[..s.len()];
        inner.copy_from_slice(s.as_bytes());
        Ok(Self(buf, s.len()))
    }
}

impl From<Utf8Error> for StrErr {
    fn from(value: Utf8Error) -> Self {
        StrErr::Utf8Error(value)
    }
}

#[derive(Debug)]
pub enum StrErr {
    MismatchedLength(MismatchedLengthDetails),
    Utf8Error(Utf8Error),
    InsufficientSpace,
}

#[derive(Debug)]
pub struct MismatchedLengthDetails {
    bytes_read_size: usize,
    expected_size: usize,
}

impl Display for StrErr {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StrErr::MismatchedLength(MismatchedLengthDetails {
                bytes_read_size,
                expected_size,
            }) => write!(
                f,
                "String is guaranteed to be {expected_size} bytes, read {bytes_read_size} bytes."
            ),
            StrErr::Utf8Error(utf8_error) => write!(f, "{utf8_error}"),
            StrErr::InsufficientSpace => {
                write!(f, "Insufficient room to append bytes to fixed size string")
            }
        }
    }
}

impl Error for StrErr {}

impl<const SIZE: usize> Display for Str<SIZE> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl<const SIZE: usize> TryFrom<&str> for Str<SIZE> {
    type Error = StrErr;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        <Str<SIZE> as FromStr>::from_str(value)
    }
}

impl<const SIZE: usize> Deref for Str<SIZE> {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

impl<const SIZE: usize> AsRef<str> for Str<SIZE> {
    fn as_ref(&self) -> &str {
        self
    }
}

#[cfg(test)]
pub mod test {
    extern crate std;
    use super::*;

    #[test]
    fn basic() {
        let str: Str<12> = Str::new("hello world!");
        let string = "hello world!";
        assert_eq!(&*str, string);
    }

    #[test]
    #[cfg(feature = "nightly")]
    fn concat_str() {
        let str0: Str<8> = Str::new("hello");
        let str1: Str<16> = Str::new(" world!");
        let new: Str<24> = str0.concat_str(&str1);
        assert_eq!(*new, *"hello world!");
        assert_eq!(new.buffer_size(), 24);
    }

    #[test]
    #[cfg(feature = "nightly")]
    fn concat_str_edge_cases() {
        fn generic_concat<const A: usize, const B: usize>(
            a: &Str<A>,
            b: &Str<B>,
        ) -> Str<core::gca!(CONCAT_SIZE::<A, B>)> {
            a.concat_str(b)
        }

        // Zero-sized buffers
        let empty0: Str<0> = Str::empty();
        let empty1: Str<0> = Str::empty();
        let both_empty: Str<0> = empty0.concat_str(&empty1);
        assert_eq!(both_empty.as_str(), "");
        assert_eq!(both_empty.buffer_size(), 0);

        let a: Str<4> = Str::new("🦀");
        let left_empty: Str<4> = empty0.concat_str(&a);
        assert_eq!(left_empty.as_str(), "🦀");
        let right_empty: Str<4> = a.concat_str(&empty0);
        assert_eq!(right_empty.as_str(), "🦀");

        // Chaining and generic wrapper
        let b: Str<3> = Str::new("€");
        let c: Str<2> = Str::new("é");
        let ab: Str<7> = generic_concat(&a, &b);
        let abc: Str<9> = ab.concat_str(&c);
        assert_eq!(abc.as_str(), "🦀€é");
        assert_eq!(abc.len(), 9);
        assert_eq!(abc.buffer_size(), 9);
    }

    #[test]
    fn overwrite() {
        let mut str: Str<4> = Str::new("top");
        let str1: Str<4> = Str::new("kek");
        str.overwrite(&str1);
        assert_eq!(str, str1);
    }

    #[test]
    fn try_append() {
        let mut str: Str<10> = Str::new("bottom");
        let str1: Str<4> = Str::new(" kek");
        str.try_append_str(&str1).expect("buffer too small");
        assert_eq!(str, Str::new("bottom kek"))
    }

    #[test]
    #[should_panic]
    fn append_too_large() {
        let mut str: Str<9> = Str::new("bottom");
        let str1: Str<4> = Str::new(" kek");
        str.try_append_str(&str1).expect("buffer too small");
    }

    #[test]
    #[should_panic]
    fn write_too_small() {
        let mut str: Str<3> = Str::new("try");
        let str1: Str<2> = Str::new("me");
        str.write_exact(&str1);
    }

    #[test]
    #[should_panic]
    fn write_too_big() {
        let mut str: Str<3> = Str::new("try");
        let str1: Str<4> = Str::new("me");
        str.write_exact(&str1);
    }

    #[test]
    fn try_push() {
        let mut str: Str<3> = Str::empty();
        str.try_push('a').unwrap();
        str.try_push('b').unwrap();
        str.try_push('c').unwrap();
        assert_eq!(str.as_str(), "abc");
    }

    #[test]
    #[should_panic]
    fn try_push_panic() {
        let mut str: Str<2> = Str::empty();
        str.try_push('a').unwrap();
        str.try_push('b').unwrap();
        str.try_push('c').unwrap();
    }

    #[test]
    fn push_unchecked() {
        let mut str: Str<3> = Str::empty();
        unsafe {
            str.push_unchecked('a');
            str.push_unchecked('b');
            str.push_unchecked('c');
        }
        assert_eq!(str.as_str(), "abc");
    }

    #[test]
    fn try_from_bytes_bounds_and_utf8() {
        // Valid UTF-8 shorter than and equal to SIZE
        let s: Str<4> = Str::try_from_bytes(b"hi").unwrap();
        assert_eq!(s.as_str(), "hi");
        assert_eq!(s.len(), 2);

        let exact: Str<4> = Str::try_from_bytes("🦀".as_bytes()).unwrap();
        assert_eq!(exact.as_str(), "🦀");
        assert_eq!(exact.len(), 4);

        // Zero-sized buffer with empty slice succeeds; non-empty fails
        let zero: Str<0> = Str::try_from_bytes(b"").unwrap();
        assert_eq!(zero.as_str(), "");
        assert!(matches!(
            Str::<0>::try_from_bytes(b"a"),
            Err(StrErr::MismatchedLength(_))
        ));

        // Oversized valid UTF-8 must return Err instead of overflowing the buffer
        assert!(matches!(
            Str::<4>::try_from_bytes(b"hello"),
            Err(StrErr::MismatchedLength(_))
        ));
        assert!(matches!(
            Str::<4>::try_from(b"hello".as_slice()),
            Err(StrErr::MismatchedLength(_))
        ));

        // Invalid UTF-8 returns Utf8Error
        assert!(matches!(
            Str::<4>::try_from_bytes(&[0xFF, 0xFE]),
            Err(StrErr::Utf8Error(_))
        ));
    }

    #[test]
    fn try_overwrite_bounds_and_old_len() {
        let mut s: Str<6> = Str::new("hi");

        // Oversized input must fail without mutating self
        assert!(matches!(
            s.try_overwrite("too long"),
            Err(StrErr::InsufficientSpace)
        ));
        assert_eq!(s.as_str(), "hi");
        assert_eq!(s.len(), 2);

        // Valid overwrite returns the old Str with its original length (not SIZE)
        let old = s.try_overwrite("€!").unwrap();
        assert_eq!(old.as_str(), "hi");
        assert_eq!(old.len(), 2);
        assert_eq!(s.as_str(), "€!");
        assert_eq!(s.len(), 4);
    }

    #[test]
    fn overwrite_returns_old_len_and_is_unwind_safe() {
        let mut s: Str<4> = Str::new("top");
        let old = s.overwrite("a");
        assert_eq!(old.as_str(), "top");
        assert_eq!(old.len(), 3);
        assert_eq!(s.as_str(), "a");
        assert_eq!(s.len(), 1);

        // Overwriting with an oversized string panics without corrupting multi-byte UTF-8
        let mut utf8: Str<4> = Str::new("🦀");
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            utf8.overwrite("too long");
        }));
        assert!(res.is_err());
        assert_eq!(utf8.as_str(), "🦀");
        assert_eq!(utf8.len(), 4);
    }

    #[test]
    fn write_exact_updates_len_and_preserves_utf8() {
        // Non-empty Str overwritten with multi-byte UTF-8 of exact SIZE
        let mut s: Str<3> = Str::new("a");
        s.write_exact("€");
        assert_eq!(s.len(), 3);
        assert_eq!(s.as_str(), "€");

        // Repeated write_exact must not accumulate length past SIZE
        s.write_exact("xyz");
        assert_eq!(s.len(), 3);
        assert_eq!(s.as_str(), "xyz");

        // Mismatched size panics without corrupting existing contents
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            s.write_exact("no");
        }));
        assert!(res.is_err());
        assert_eq!(s.len(), 3);
        assert_eq!(s.as_str(), "xyz");
    }

    #[test]
    fn write_different_lengths_preserves_utf8() {
        // Shorter Str written over multi-byte UTF-8 Str must not panic or split UTF-8
        let mut a: Str<4> = Str::new("€");
        let b: Str<4> = Str::new("x");
        a.write(&b);
        assert_eq!(a.len(), 1);
        assert_eq!(a.as_str(), "x");

        // Longer multi-byte Str written over shorter Str
        let c: Str<4> = Str::new("🦀");
        a.write(&c);
        assert_eq!(a.len(), 4);
        assert_eq!(a.as_str(), "🦀");
    }

    #[test]
    fn try_push_multibyte_utf8() {
        // 1 + 2 + 3 + 4 = 10 bytes
        let mut s: Str<10> = Str::empty();
        s.try_push('a').unwrap();
        s.try_push('é').unwrap();
        s.try_push('€').unwrap();
        s.try_push('🦀').unwrap();
        assert_eq!(s.len(), 10);
        assert_eq!(s.as_str(), "aé€🦀");
        assert!(core::str::from_utf8(s.as_bytes()).is_ok());

        // Insufficient space for a multi-byte char even when some bytes remain
        let mut partial: Str<4> = Str::new("ab");
        assert!(matches!(
            partial.try_push('€'),
            Err(StrErr::InsufficientSpace)
        ));
        assert!(matches!(
            partial.try_push('🦀'),
            Err(StrErr::InsufficientSpace)
        ));
        assert_eq!(partial.as_str(), "ab");
        assert_eq!(partial.len(), 2);

        // 2-byte char fits in the remaining 2 bytes
        partial.try_push('é').unwrap();
        assert_eq!(partial.as_str(), "abé");
        assert_eq!(partial.len(), 4);
    }

    #[test]
    fn push_unchecked_multibyte_utf8() {
        let mut s: Str<10> = Str::empty();
        unsafe {
            s.push_unchecked('a');
            s.push_unchecked('é');
            s.push_unchecked('€');
            s.push_unchecked('🦀');
        }
        assert_eq!(s.len(), 10);
        assert_eq!(s.as_str(), "aé€🦀");
        assert!(core::str::from_utf8(s.as_bytes()).is_ok());
    }

    #[test]
    fn try_append_str_multibyte_and_overflow() {
        let mut s: Str<8> = Str::new("€");
        s.try_append_str("🦀").unwrap();
        assert_eq!(s.len(), 7);
        assert_eq!(s.as_str(), "€🦀");

        // 1 byte left: 2-byte string fails without modifying self
        assert!(matches!(
            s.try_append_str("é"),
            Err(StrErr::InsufficientSpace)
        ));
        assert_eq!(s.as_str(), "€🦀");
        assert_eq!(s.len(), 7);
    }

    #[test]
    fn partial_eq_and_hash_consistency() {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::Hasher;

        let hash_of = |v: &Str<8>| {
            let mut h = DefaultHasher::new();
            v.hash(&mut h);
            h.finish()
        };

        let a: Str<8> = Str::new("hi");
        let mut b: Str<8> = Str::new("longer!!");
        b.overwrite("hi");
        assert_eq!(a, b);
        assert_eq!(hash_of(&a), hash_of(&b));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_visit_bytes_bounds() {
        use serde::de::{Visitor, value::Error as ValueError};
        use crate::serde_integration::StrVisitor;

        let ok = StrVisitor::<4>.visit_bytes::<ValueError>(b"hi").unwrap();
        assert_eq!(ok.as_str(), "hi");

        // Oversized bytes must return Err rather than triggering OOB UB
        assert!(StrVisitor::<4>.visit_bytes::<ValueError>(b"hello").is_err());

        // Invalid UTF-8 must return Err
        assert!(StrVisitor::<4>.visit_bytes::<ValueError>(&[0xFF]).is_err());
    }
}
