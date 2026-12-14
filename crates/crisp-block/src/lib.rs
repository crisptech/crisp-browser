//! Filter engine for the Crisp browser: parses Adblock Plus / uBlock Origin style filter
//! lists, decides whether a request is blocked, looks up cosmetic selectors and exports
//! network rules as a WebKit content rule list. Written from scratch, no dependencies.

mod engine;
mod matcher;
mod parse;
mod webkit;

#[cfg(test)]
mod bench;

pub use engine::{Decision, Engine, Verdict};
pub use matcher::{host_of, registrable_domain};
pub use parse::{CosmeticRule, NetworkRule, ParseStats, ResourceType, ScriptletRule};
pub use webkit::ExportStats;
