//! Snezhok core: pure snow simulation and configuration, no OS dependencies.

pub mod config;
pub mod sim;

pub use config::{Config, Density, FlakeSize, Speed, Wind};
pub use sim::{Drift, Engine, Flake, FlakeKind, Monitor, Rng};
