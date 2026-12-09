use globset::Glob;
use maat_domain::FeatureId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::map::FeatureMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AnchorMatch {
    pub path: String,
    pub anchor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TouchedFeature {
    pub id: FeatureId,
    pub title: String,
    pub matches: Vec<AnchorMatch>,
}

pub fn touched_by(map: &FeatureMap, paths: &[String]) -> Vec<TouchedFeature> {
    let normalized: Vec<String> = paths
        .iter()
        .map(|p| p.replace('\\', "/").trim_start_matches("./").to_owned())
        .collect();
    map.features
        .iter()
        .filter_map(|loaded| {
            let feature = &loaded.feature;
            let anchors = &feature.anchors;
            let globs = anchors.files.iter().chain(&anchors.tests);
            let exact = anchors
                .contains
                .iter()
                .map(|c| &c.path)
                .chain(&anchors.machines)
                .chain(std::iter::once(&loaded.path));
            let mut found = Vec::new();
            for pattern in globs {
                let Ok(glob) = Glob::new(pattern) else {
                    continue;
                };
                let matcher = glob.compile_matcher();
                for path in normalized.iter().filter(|p| matcher.is_match(p.as_str())) {
                    found.push(AnchorMatch {
                        path: path.clone(),
                        anchor: pattern.clone(),
                    });
                }
            }
            for anchor in exact {
                for path in normalized.iter().filter(|p| *p == anchor) {
                    found.push(AnchorMatch {
                        path: path.clone(),
                        anchor: anchor.clone(),
                    });
                }
            }
            found.sort_by(|a, b| (&a.path, &a.anchor).cmp(&(&b.path, &b.anchor)));
            found.dedup();
            (!found.is_empty()).then(|| TouchedFeature {
                id: feature.id.clone(),
                title: feature.title.clone(),
                matches: found,
            })
        })
        .collect()
}
