import { useEffect, useState, type RefObject } from "react";

/** True once the element has come near the viewport (always true where IntersectionObserver is missing). */
export function useNearViewport(ref: RefObject<Element | null>): boolean {
  const [near, setNear] = useState(() => typeof IntersectionObserver === "undefined");
  useEffect(() => {
    if (near || !ref.current) return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          setNear(true);
          io.disconnect();
        }
      },
      { rootMargin: "300px" },
    );
    io.observe(ref.current);
    return () => io.disconnect();
  }, [near, ref]);
  return near;
}

/** Runs at most `n` tasks at once (thumbnails and ffprobe are not free). */
function limiter(n: number) {
  let active = 0;
  const waiting: (() => void)[] = [];
  const next = () => {
    if (active >= n) return;
    const run = waiting.shift();
    if (run) {
      active++;
      run();
    }
  };
  return <T>(task: () => Promise<T>): Promise<T> =>
    new Promise<T>((resolve, reject) => {
      waiting.push(() =>
        task()
          .then(resolve, reject)
          .finally(() => {
            active--;
            next();
          }),
      );
      next();
    });
}

const queue = limiter(4);
const cache = new Map<string, Promise<unknown>>();

/** Loads once per key (key includes the file's size and time), queued. Failures are not cached. */
export function cachedLoad<T>(key: string, load: () => Promise<T>): Promise<T> {
  const hit = cache.get(key) as Promise<T> | undefined;
  if (hit) return hit;
  if (cache.size > 4000) cache.clear();
  const p = queue(load);
  cache.set(key, p);
  p.catch(() => cache.delete(key));
  return p;
}

export const clearAssetCacheForTests = () => cache.clear();
