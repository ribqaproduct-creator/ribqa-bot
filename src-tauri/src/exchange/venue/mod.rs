//! Order venues other than Binance, through the official ccxt crate.

// ccxt reports every error as a panic that it catches (`catch_unwind`). With
// `panic = "abort"` each exchange error would kill the app instead.
#[cfg(panic = "abort")]
compile_error!("the ccxt venues need panic = \"unwind\"");

pub mod bybit_slots;
pub mod caps;
pub mod ccxt;
pub mod generic;
/// Hyperliquid: our own EIP-712 signer and client (0.4.1), not ccxt.
pub mod hyperliquid;
pub mod keycheck;
/// OKX: our own signed client (v0.4.0), not ccxt.
pub mod okx;

#[cfg(test)]
mod ccxt_spike_tests;
