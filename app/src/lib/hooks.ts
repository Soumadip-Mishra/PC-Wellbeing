import { useCallback, useEffect, useRef, useState } from "react";

/** Live screens refresh this often while visible; spans are flushed every 30 s. */
const REFRESH_MS = 30_000;

/**
 * Loads a report whenever `key` changes. While `live` (the period shown
 * includes now), it refreshes every 30 s while the window is visible and
 * whenever it becomes visible. A response that arrives after a newer request
 * started is dropped, so stepping quickly between days never shows a stale
 * one.
 */
export function useReport<T>(key: string, fetch: () => Promise<T>, live: boolean) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const fetchRef = useRef(fetch);
  const latest = useRef(0);

  useEffect(() => {
    fetchRef.current = fetch;
  });

  // `key` stands in for everything `fetch` depends on.
  const load = useCallback(() => {
    const request = ++latest.current;
    fetchRef
      .current()
      .then((result) => {
        if (request !== latest.current) return;
        setData(result);
        setError(null);
      })
      .catch((e: unknown) => {
        if (request === latest.current) setError(String(e));
      });
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    load();
    if (!live) return;
    const refresh = () => {
      if (document.visibilityState === "visible") load();
    };
    const timer = setInterval(refresh, REFRESH_MS);
    document.addEventListener("visibilitychange", refresh);
    window.addEventListener("focus", refresh);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", refresh);
      window.removeEventListener("focus", refresh);
    };
  }, [load, live]);

  return { data, error, reload: load };
}

const REDUCED = "(prefers-reduced-motion: reduce)";

/** Whether the OS asks for reduced motion; follows changes live. */
export function useReducedMotion(): boolean {
  const [reduced, setReduced] = useState(() => window.matchMedia(REDUCED).matches);
  useEffect(() => {
    const query = window.matchMedia(REDUCED);
    const update = () => setReduced(query.matches);
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, []);
  return reduced;
}
