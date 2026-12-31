// The rows of a page of a table, and which of their values are new since they were last read.

import { useCallback, useRef, useState } from './library/htm-preact.js';
import { useLive } from './live.js';
import { matchesOf, pageOf } from './statements.js';

export function changesOf(before, rows, key) {
  if (!before || !key) return new Map();
  const known = new Map(before.map((row) => [row[key], row]));
  const changes = new Map();
  for (const row of rows) {
    const old = known.get(row[key]);
    const names = Object.keys(row).filter((name) => !old || old[name] !== row[name]);
    if (names.length > 0) changes.set(row[key], new Set(names));
  }
  return changes;
}

// `view` is what is looked for, in which order, and which page. `matches` is `null` if nothing is looked for.
export function useRows(app, table, columns, key, view, onError) {
  const [read, setRead] = useState({ rows: null, matches: null, changes: new Map(), time: 0 });
  const last = useRef({ view: null, rows: null });

  const load = useCallback(async (_, isOver) => {
    const page = pageOf(table, columns, view);
    const all = matchesOf(table, columns, view.search);
    const counting = view.search ? app.query(all.sql, all.params) : null;
    const [rows, counted] = await Promise.all([app.query(page.sql, page.params), counting]);
    if (isOver()) return;
    const before = last.current.view === view ? last.current.rows : null;
    last.current = { view, rows };
    const changes = changesOf(before, rows, key);
    setRead(({ time }) => ({ rows, matches: counted?.[0].rows ?? null, changes, time: time + 1 }));
  }, [app, table, columns, view]);

  const reload = useLive(app, (name) => name === table, load, onError);
  return [read, reload];
}
