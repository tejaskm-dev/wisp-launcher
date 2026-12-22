/**
 * Folds a burst of calls into few runs of `work`: the first runs at once, then at most one every
 * `gapMs`, never two at the same time, and always one after the last call. A busy server's chat
 * changes many times a second; its lines are fetched a few times a second at most.
 */
export function coalesce(work: () => Promise<unknown>, gapMs: number): { run: () => void; stop: () => void } {
  let running = false;
  let again = false;
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  const go = () => {
    running = true;
    again = false;
    const started = Date.now();
    const next = () => {
      running = false;
      if (stopped) return;
      timer = setTimeout(
        () => {
          timer = null;
          if (again) go();
        },
        Math.max(0, gapMs - (Date.now() - started)),
      );
    };
    work().then(next, next);
  };
  return {
    run: () => {
      if (stopped) return;
      if (running || timer !== null) again = true;
      else go();
    },
    stop: () => {
      stopped = true;
      if (timer !== null) clearTimeout(timer);
    },
  };
}
