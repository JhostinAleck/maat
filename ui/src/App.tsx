import { useEffect, useState } from "react";
import type { Decision } from "./generated/decision";
import { GateDecision } from "./gate/GateDecision";
import { useMessages } from "./i18n/context";

type State =
  { kind: "loading" } | { kind: "error"; message: string } | { kind: "ready"; decision: Decision };

export function App() {
  const t = useMessages();
  const [state, setState] = useState<State>({ kind: "loading" });

  useEffect(() => {
    const controller = new AbortController();
    fetch("./api/decision", { signal: controller.signal })
      .then(async (res) => {
        if (!res.ok) throw new Error(`HTTP ${String(res.status)}`);
        setState({ kind: "ready", decision: (await res.json()) as Decision });
      })
      .catch((err: unknown) => {
        if (controller.signal.aborted) return;
        setState({ kind: "error", message: err instanceof Error ? err.message : String(err) });
      });
    return () => {
      controller.abort();
    };
  }, []);

  switch (state.kind) {
    case "loading":
      return <p>{t.loading}</p>;
    case "error":
      return <p role="alert">{t.loadFailed(state.message)}</p>;
    case "ready":
      return <GateDecision decision={state.decision} />;
  }
}
