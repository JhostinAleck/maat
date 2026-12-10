import { useCallback, useEffect, useState, type ReactNode } from "react";
import { api } from "./api/client";
import { useResource, type Resource } from "./api/useResource";
import { FeatureMapView } from "./features/FeatureMapView";
import { FeatureView } from "./features/FeatureView";
import { GateDecision } from "./gate/GateDecision";
import { MachineDiagram } from "./machines/MachineDiagram";
import { PolicyView } from "./policy/PolicyView";
import { useMessages } from "./i18n/context";
import { href, parseRoute, type Route } from "./routing/route";

function useHashRoute(): Route {
  const [route, setRoute] = useState(() => parseRoute(window.location.hash));
  useEffect(() => {
    const onChange = () => {
      setRoute(parseRoute(window.location.hash));
    };
    window.addEventListener("hashchange", onChange);
    return () => {
      window.removeEventListener("hashchange", onChange);
    };
  }, []);
  return route;
}

function Loaded<T>({
  resource,
  children,
}: {
  resource: Resource<T>;
  children: (value: T) => ReactNode;
}) {
  const t = useMessages();
  switch (resource.kind) {
    case "loading":
      return <p>{t.loading}</p>;
    case "error":
      return <p role="alert">{t.loadFailed(resource.message)}</p>;
    case "ready":
      return <>{children(resource.value)}</>;
  }
}

function FeaturesPage({ id }: { id?: string }) {
  const t = useMessages();
  const resource = useResource(api.featureMap, "feature-map");
  return (
    <Loaded resource={resource}>
      {(report) => {
        if (id === undefined) return <FeatureMapView report={report} />;
        const feature = report.features.find((f) => f.feature.id === id);
        if (!feature) return <p role="alert">{t.features.notFound(id)}</p>;
        return (
          <>
            <FeatureView report={feature} />
            {(feature.feature.anchors?.machines ?? []).map((path) => (
              <MachineSection key={path} path={path} />
            ))}
          </>
        );
      }}
    </Loaded>
  );
}

function MachineSection({ path }: { path: string }) {
  const load = useCallback((signal: AbortSignal) => api.machine(path, signal), [path]);
  const resource = useResource(load, `machine:${path}`);
  return (
    <Loaded resource={resource}>
      {(overview) => <MachineDiagram path={path} overview={overview} />}
    </Loaded>
  );
}

function GatePage({ id }: { id: string }) {
  const load = useCallback((signal: AbortSignal) => api.gate(id, signal), [id]);
  const resource = useResource(load, `gate:${id}`);
  return (
    <Loaded resource={resource}>{(report) => <GateDecision decision={report.decision} />}</Loaded>
  );
}

function PolicyPage() {
  const [version, setVersion] = useState(0);
  const resource = useResource(api.policy, `policy:${String(version)}`);
  return (
    <Loaded resource={resource}>
      {(policy) => (
        <PolicyView
          policy={policy}
          actions={{
            preview: api.previewPolicy,
            apply: api.applyPolicy,
            applied: () => {
              setVersion((v) => v + 1);
            },
          }}
        />
      )}
    </Loaded>
  );
}

function Page({ route }: { route: Route }) {
  const t = useMessages();
  switch (route.kind) {
    case "features":
      return <FeaturesPage />;
    case "feature":
      return <FeaturesPage id={route.id} />;
    case "gate":
      return <GatePage id={route.id} />;
    case "policy":
      return <PolicyPage />;
    case "not-found":
      return <p role="alert">{t.pageNotFound}</p>;
  }
}

export function App() {
  const t = useMessages();
  const route = useHashRoute();
  return (
    <>
      <header className="topbar">
        <strong>MAAT</strong>
        <nav>
          <a
            href={href({ kind: "features" })}
            aria-current={
              route.kind === "features" || route.kind === "feature" ? "page" : undefined
            }
          >
            {t.nav.features}
          </a>
          <a
            href={href({ kind: "gate", id: "merge" })}
            aria-current={route.kind === "gate" ? "page" : undefined}
          >
            {t.nav.gate}
          </a>
          <a
            href={href({ kind: "policy" })}
            aria-current={route.kind === "policy" ? "page" : undefined}
          >
            {t.nav.policy}
          </a>
        </nav>
      </header>
      <main>
        <Page route={route} />
      </main>
    </>
  );
}
