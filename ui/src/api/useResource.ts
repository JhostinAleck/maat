import { useEffect, useState } from "react";

export type Resource<T> =
  { kind: "loading" } | { kind: "error"; message: string } | { kind: "ready"; value: T };

export function useResource<T>(
  load: (signal: AbortSignal) => Promise<T>,
  key: string,
): Resource<T> {
  const [state, setState] = useState<{ key: string; resource: Resource<T> }>({
    key,
    resource: { kind: "loading" },
  });

  useEffect(() => {
    const controller = new AbortController();
    load(controller.signal)
      .then((value) => {
        setState({ key, resource: { kind: "ready", value } });
      })
      .catch((err: unknown) => {
        if (controller.signal.aborted) return;
        const message = err instanceof Error ? err.message : String(err);
        setState({ key, resource: { kind: "error", message } });
      });
    return () => {
      controller.abort();
    };
  }, [load, key]);

  return state.key === key ? state.resource : { kind: "loading" };
}
