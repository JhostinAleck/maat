pub mod date;
pub mod document;
pub mod resolve;
pub mod weakening;

pub use date::Date;
pub use document::{
    ExceptionSpec, GateDef, HookEvent, PluginSpec, PolicyDocument, RuleSpec, parse,
};
pub use resolve::{
    Layer, Origin, PolicyError, ResolvedException, ResolvedPlugin, ResolvedPolicy, ResolvedRule,
    resolve,
};
pub use weakening::{Weakening, weakenings};
