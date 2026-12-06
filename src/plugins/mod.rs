pub mod api_registry;
pub mod abi;
pub mod fault;
pub mod icon;
pub mod lifecycle;
pub mod identity;
pub mod upgrade;

pub use abi::{AbiVerdict, PluginAbi, ABI_MAJOR, ABI_MINOR};
pub use fault::{handle_fault, FaultAction, PluginFault, StartupPlan};
pub use icon::{PluginIcon, FALLBACK_GLYPH};
pub use identity::{identity_hash, Identity};
pub use lifecycle::{PluginSet, UnloadReport};
pub use upgrade::{decide_upgrade, UpgradeDecision, UpgradeRequest};
pub use api_registry::{
    ApiDescriptor, ApiFn, ApiRegistry, CallOutcome, CallResult, ComposedView,
    OverlayLayer, OverlayResult, PluginApi, Probe, RegisterResult,
};
