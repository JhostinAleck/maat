import type { FeatureStatus } from "../generated/feature-map";

export const featureTone: Record<FeatureStatus, string> = {
  verified: "ok",
  failing: "bad",
  broken: "bad",
  unverified: "warn",
};
