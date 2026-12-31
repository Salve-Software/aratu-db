// What was typed into the cells of a table and is not saved yet: for each row, by its key, the text of each changed column.

import { useState } from './library/htm-preact.js';

export function edited(edits, id, name, text, saved) {
  const { [name]: _, ...others } = edits.get(id) ?? {};
  const values = text === saved ? others : { ...others, [name]: text };
  const next = new Map(edits);
  if (Object.keys(values).length > 0) next.set(id, values);
  else next.delete(id);
  return next;
}

export const countOf = (edits) => [...edits.values()].reduce((sum, values) => sum + Object.keys(values).length, 0);

// `save` changes one row, and what it refuses stays an edit. So does what was typed meanwhile.
export function useEdits(save, reload, onError) {
  const [edits, setEdits] = useState(new Map());

  async function saveAll() {
    const saved = new Map();
    for (const [id, values] of edits) {
      await save(id, values).then(() => saved.set(id, values), onError);
    }
    await reload();
    setEdits((now) => new Map([...now].filter(([id, values]) => saved.get(id) !== values)));
    return saved.size === edits.size;
  }

  return {
    edits,
    edit: (id, name, text, saved) => setEdits((before) => edited(before, id, name, text, saved)),
    forget: (ids = [...edits.keys()]) => setEdits((before) => new Map([...before].filter(([id]) => !ids.includes(id)))),
    saveAll,
  };
}
