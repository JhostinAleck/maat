import { href, parseRoute, type Route } from "./route";

test.each([
  ["", { kind: "features" }],
  ["#/", { kind: "features" }],
  ["#/features/orders.place", { kind: "feature", id: "orders.place" }],
  ["#/gates/merge", { kind: "gate", id: "merge" }],
  ["#/features", { kind: "not-found", path: "/features" }],
  ["#/features/a/b", { kind: "not-found", path: "/features/a/b" }],
] as const)("parseRoute(%j)", (hash, expected) => {
  expect(parseRoute(hash)).toEqual(expected);
});

test.each<Route>([
  { kind: "features" },
  { kind: "feature", id: "orders.place" },
  { kind: "gate", id: "merge" },
])("href and parseRoute round-trip %j", (route) => {
  expect(parseRoute(href(route))).toEqual(route);
});
