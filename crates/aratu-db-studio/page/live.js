// What is read from an app, and read again after the app writes.

import { useCallback, useEffect, useRef } from './library/htm-preact.js';

const PAUSE = 150;

const pause = () => new Promise((over) => setTimeout(over, PAUSE));

// One reading at a time, and one more that waits: whoever asks in the meantime gets that one.
function readingOf(read) {
  let isOver = false;
  let last = Promise.resolve();
  let next = null;
  let news = [];
  function again(told) {
    news.push(...told);
    if (!next) {
      next = last.then(() => {
        const heard = news;
        [next, news] = [null, []];
        return isOver ? undefined : read(heard, () => isOver);
      });
      last = next.then(pause);
    }
    return next;
  }
  return { again, end: () => (isOver = true) };
}

// Calls `read` now, and with the names of the tables after each write to one that `isAbout` picks. `null` stands for all of them.
// Returns what reads again, and tells when that is done.
export function useLive(app, isAbout, read, onError) {
  const reading = useRef(null);
  useEffect(() => {
    if (!app) return;
    const { again, end } = readingOf((told, isOver) => read(told, isOver).catch((error) => !isOver() && onError(error)));
    reading.current = again;
    again([null]);
    const stop = app.onChange((tables) => {
      const about = tables.filter(isAbout);
      if (about.length > 0) again(about);
    });
    return () => {
      end();
      stop();
    };
  }, [app, read]);
  return useCallback(() => reading.current([null]), []);
}
