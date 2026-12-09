//! Integration tests of the TOF400F drivers.

#[cfg(feature = "async")]
mod asynch;
mod golden;
mod i2c;
mod properties;
mod serial;
mod timing;
