pub mod document;
pub mod map;
pub mod plugin;
pub mod status;
pub mod touch;

pub use document::{Anchors, DEFAULT_DIR, Feature, Risk, TextAnchor};
pub use map::{FeatureMap, LoadedFeature, Repository, check_all, check_feature, load};
pub use plugin::verify;
pub use status::{FeatureStatus, status};
pub use touch::{AnchorMatch, TouchedFeature, touched_by};
