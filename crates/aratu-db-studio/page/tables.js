// The tables of an app and how many rows each has, also after the app writes.

import { useCallback, useRef, useState } from './library/htm-preact.js';
import { useLive } from './live.js';
import { countsOf } from './statements.js';

export const isInternal = (name) => name.startsWith('_');

// The tables are `null` until they are read, also those of another database.
export function useTables(app, database, onError) {
  const [read, setRead] = useState({ database: null, tables: null });
  const known = useRef(new Map());

  const load = useCallback(async (told, isOver) => {
    const isAll = told.some((name) => !known.current.has(name));
    const names = isAll ? (await app.ask('listTables')).map(({ name }) => name) : [...new Set(told)];
    const counts = names.length > 0 ? await app.query(countsOf(names)) : [];
    if (isOver()) return;
    const counted = counts.map(({ at, rows }) => [names[at], rows]);
    known.current = new Map(isAll ? counted : [...known.current, ...counted]);
    setRead({ database, tables: known.current });
  }, [app]);

  const reload = useLive(app, () => true, load, onError);
  return [read.database === database ? read.tables : null, reload];
}
