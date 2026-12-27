//! Plans, AI usage and credits of the platform (docs/architecture/billing.md). Self-host uses none of this.
//!
//! Money is whole micro-dollars (1 dollar = 1,000,000) in an `i64`.
#![deny(clippy::float_arithmetic)]

pub mod checkout;
pub mod prices;
pub mod refusal;
pub mod stripe;
pub mod sync;
pub mod wallet;

pub const MICROS_PER_DOLLAR: i64 = 1_000_000;

/// The AI usage each paid month includes (BR-PLN-03).
pub const ALLOWANCE_MICROS: i64 = 15 * MICROS_PER_DOLLAR;

/// The amounts of credit a person can buy (BR-PLN-16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreditPack {
    Ten,
    Twenty,
    Fifty,
}

impl CreditPack {
    pub const ALL: [Self; 3] = [Self::Ten, Self::Twenty, Self::Fifty];

    pub fn dollars(self) -> u32 {
        match self {
            Self::Ten => 10,
            Self::Twenty => 20,
            Self::Fifty => 50,
        }
    }

    pub fn micros(self) -> i64 {
        i64::from(self.dollars()) * MICROS_PER_DOLLAR
    }
}
