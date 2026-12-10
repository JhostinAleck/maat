export type Route =
  | { kind: "features" }
  | { kind: "feature"; id: string }
  | { kind: "gate"; id: string }
  | { kind: "policy" }
  | { kind: "not-found"; path: string };

export function parseRoute(hash: string): Route {
  const path = hash.replace(/^#/, "") || "/";
  const segments = path
    .split("/")
    .filter((s) => s.length > 0)
    .map(decodeURIComponent);
  const [head, id, ...rest] = segments;
  if (head === undefined) return { kind: "features" };
  if (head === "policy" && id === undefined) return { kind: "policy" };
  if (rest.length === 0 && id !== undefined && head === "features") return { kind: "feature", id };
  if (rest.length === 0 && id !== undefined && head === "gates") return { kind: "gate", id };
  return { kind: "not-found", path };
}

export function href(route: Route): string {
  switch (route.kind) {
    case "features":
      return "#/";
    case "feature":
      return `#/features/${encodeURIComponent(route.id)}`;
    case "gate":
      return `#/gates/${encodeURIComponent(route.id)}`;
    case "policy":
      return "#/policy";
    case "not-found":
      return `#${route.path}`;
  }
}
