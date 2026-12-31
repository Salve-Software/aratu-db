// The rows of a table as a sheet of cells. The keyboard works in it too: arrows, Enter, Tab, Escape, and a letter to type over a
// value. With Shift, Space selects the row and Enter opens it.

import { html, useMemo, useRef, useState } from './library/htm-preact.js';
import { Check } from './check.js';
import { Icon } from './icon.js';
import { ACTIVE_CELL, Row } from './row.js';
import { asText, isBoolean, isNumber, isTrue, nameOfKind } from './columns.js';

const STEPS = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };

function Heading({ column, order, onOrder }) {
  const isOrdered = order?.column === column.name;
  const sorted = order?.isDescending ? 'descending' : 'ascending';
  return html`
    <th scope="col" aria-sort=${isOrdered ? sorted : undefined} data-number=${isNumber(column) || undefined}>
      <button class="heading" onClick=${() => onOrder(column.name)}>
        ${column.pk > 0 && html`<${Icon} name="key" size="15" />`}
        <span>${column.name}</span>
        <small>${nameOfKind(column)}</small>
        ${isOrdered && html`<${Icon} name=${order.isDescending ? 'down' : 'up'} size="15" />`}
      </button>
    </th>
  `;
}

function nextOf(column, value) {
  if (value === null || value === '') return 'true';
  if (isTrue(value)) return 'false';
  return column.notnull === 0 ? '' : 'true';
}

export function Grid({ columns, rows, keyName, edits, selected, read, order, ...on }) {
  const { onOrder, onEdit, onSelect, onSelectAll, onOpen, onRemove } = on;
  const [active, setActive] = useState(null);
  const [editing, setEditing] = useState(null);
  const grid = useRef(null);
  const isEditable = keyName !== null;
  const idOf = (row, at) => (isEditable ? row[keyName] : at);

  const valueAt = (id, name) => edits.get(id)?.[name] ?? rows.find((row, at) => idOf(row, at) === id)?.[name] ?? null;
  const isAllSelected = isEditable && rows.length > 0 && rows.every((row) => selected.has(row[keyName]));
  const canEdit = (name) => isEditable && name !== keyName;

  function step(from, key) {
    const [down, right] = STEPS[key];
    const at = rows.findIndex((row, at) => idOf(row, at) === from.id) + down;
    const across = columns.findIndex(({ name }) => name === from.name) + right;
    if (rows[at] && columns[across]) setActive({ id: idOf(rows[at], at), name: columns[across].name });
  }

  function start(id, name, text = null) {
    if (!canEdit(name)) return;
    const column = columns.find((column) => column.name === name);
    setActive({ id, name });
    if (isBoolean(column)) onEdit(id, column, nextOf(column, valueAt(id, name)));
    else setEditing({ text });
  }

  function end(text, key) {
    const column = columns.find(({ name }) => name === active.name);
    if (text !== null) onEdit(active.id, column, text);
    setEditing(null);
    if (STEPS[key]) step(active, key);
    if (key) grid.current.focus({ preventScroll: true });
  }

  function onPaste(event) {
    if (!active || editing) return;
    event.preventDefault();
    start(active.id, active.name, event.clipboardData.getData('text/plain'));
  }

  const latest = useRef(null);
  latest.current = { end, start, onSelect, onOpen, onRemove };
  const act = useMemo(() => ({
    go: (id, name) => setActive((before) => (before?.id === id && before.name === name ? before : { id, name })),
    edit: (id, name) => latest.current.start(id, name),
    end: (text, key) => latest.current.end(text, key),
    select: (id) => latest.current.onSelect(id),
    open: (id) => latest.current.onOpen(id),
    remove: (id) => latest.current.onRemove(id),
  }), []);

  function onKeyDown(event) {
    if (editing) return;
    if (!active) {
      if (!STEPS[event.key] || rows.length === 0 || columns.length === 0) return;
      event.preventDefault();
      setActive({ id: idOf(rows[0], 0), name: columns[0].name });
      return;
    }
    const { id, name } = active;
    const isPlain = !event.metaKey && !event.ctrlKey && !event.altKey;
    if (STEPS[event.key]) step(active, event.key);
    else if (event.key === ' ' && event.shiftKey && isEditable) onSelect(id);
    else if (event.key === 'Enter' && event.shiftKey) onOpen(id);
    else if (event.key === 'Enter' || event.key === 'F2') start(id, name);
    else if (event.key === 'Escape') setActive(null);
    else if (event.key === 'c' && !isPlain) navigator.clipboard.writeText(asText(valueAt(id, name)));
    else if (event.key === 'Backspace' && canEdit(name)) onEdit(id, columns.find((column) => column.name === name), '');
    else if (event.key.length === 1 && isPlain) start(id, name, event.key);
    else return;
    event.preventDefault();
  }

  return html`
    <div
      class="grid"
      ref=${grid}
      role="group"
      aria-label="Rows"
      aria-activedescendant=${active ? ACTIVE_CELL : undefined}
      tabindex="0"
      onKeyDown=${onKeyDown}
      onPaste=${onPaste}
    >
      <table role="grid" aria-rowcount=${rows.length}>
        <thead>
          <tr>
            <th class="of-row is-first">
              ${isEditable &&
              html`<${Check}
                label="Select all rows of this page"
                isSquare
                isChecked=${isAllSelected}
                isPartly=${selected.size > 0 && !isAllSelected}
                onChange=${onSelectAll}
              />`}
            </th>
            ${columns.map((column) => html`<${Heading} key=${column.name} ...${{ column, order, onOrder }} />`)}
            <th class="rest" />
            <th class="of-row is-last" />
          </tr>
        </thead>
        <tbody>
          ${rows.map((row, at) => {
            const id = idOf(row, at);
            const isActive = active?.id === id;
            return html`<${Row}
              key=${id}
              id=${id}
              row=${row}
              columns=${columns}
              edits=${edits.get(id)}
              isSelected=${selected.has(id)}
              isEditable=${isEditable}
              active=${isActive ? active.name : null}
              editing=${isActive ? editing : null}
              changes=${read.changes.get(id)}
              time=${read.changes.has(id) ? read.time : 0}
              act=${act}
            />`;
          })}
        </tbody>
      </table>
    </div>
  `;
}
