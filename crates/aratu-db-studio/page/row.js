// A row of the grid. It is only drawn again if something of it changed.

import { Component, html, useEffect, useLayoutEffect, useRef, useState } from './library/htm-preact.js';
import { Check } from './check.js';
import { Icon } from './icon.js';
import { asText, isBoolean, isNumber, isTrue } from './columns.js';

const NEW = [
  { backgroundColor: 'var(--changed)' },
  { backgroundColor: 'var(--changed)', offset: 0.35 },
  { backgroundColor: 'transparent' },
];
const NEW_FOR = 1_600;
export const ACTIVE_CELL = 'active-cell';

function Editor({ label, text, isTyped, onEnd }) {
  const [value, setValue] = useState(text);
  const field = useRef(null);
  const isOver = useRef(false);
  useLayoutEffect(() => {
    field.current.focus();
    if (isTyped) field.current.setSelectionRange(text.length, text.length);
    else field.current.select();
  }, []);
  function end(text, key) {
    if (isOver.current) return;
    isOver.current = true;
    onEnd(text, key);
  }
  function onKeyDown(event) {
    event.stopPropagation();
    if (event.key === 'Escape') end(null, 'Escape');
    if (event.key === 'Tab') end(value, event.shiftKey ? 'ArrowLeft' : 'ArrowRight');
    if (event.key === 'Enter' && !event.shiftKey) end(value, 'ArrowDown');
    if (isOver.current) event.preventDefault();
  }
  return html`
    <textarea
      class="editor"
      rows="1"
      aria-label=${label}
      spellcheck=${false}
      ref=${field}
      value=${value}
      onInput=${({ target }) => setValue(target.value)}
      onKeyDown=${onKeyDown}
      onBlur=${() => end(value)}
    />
  `;
}

function Value({ column, value, label, onTurn }) {
  if (value === null || value === undefined) return html`<i class="null">null</i>`;
  if (!isBoolean(column)) return asText(value);
  return html`<${Check} label=${label} isInRow isChecked=${isTrue(value)} onChange=${onTurn} />`;
}

function Cell({ id, column, value, edited, isActive, editing, isNew, time, act }) {
  const cell = useRef(null);
  useEffect(() => {
    if (isNew) cell.current.animate(NEW, NEW_FOR);
  }, [isNew && time]);
  useEffect(() => {
    if (isActive) cell.current.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [isActive]);
  const isEdited = edited !== undefined;
  const isEmptied = edited === '' && column.notnull === 0;
  const shown = isEmptied ? null : isEdited ? edited : value;
  const label = `${column.name}: ${asText(shown) || 'null'}`;
  return html`
    <td
      ref=${cell}
      id=${isActive ? ACTIVE_CELL : undefined}
      role="gridcell"
      data-number=${isNumber(column) || undefined}
      data-key=${column.pk > 0 || undefined}
      data-edited=${isEdited || undefined}
      data-active=${isActive || undefined}
      title=${typeof value === 'string' && value.length > 40 ? value : undefined}
      onClick=${() => act.go(id, column.name)}
      onDblClick=${() => act.edit(id, column.name)}
    >
      <${Value} column=${column} value=${shown} label=${label} onTurn=${() => act.edit(id, column.name)} />
      ${editing &&
      html`<${Editor} label=${label} text=${editing.text ?? asText(shown)} isTyped=${editing.text !== null} onEnd=${act.end} />`}
    </td>
  `;
}

function RowButton({ label, icon, onClick }) {
  return html`
    <button class="icon-button is-small" tabindex="-1" aria-label=${label} title=${label} onClick=${onClick}>
      <${Icon} name=${icon} size="16" />
    </button>
  `;
}

export class Row extends Component {
  shouldComponentUpdate(next) {
    return Object.keys(next).some((name) => next[name] !== this.props[name]);
  }

  render({ id, row, columns, edits, isSelected, isEditable, active, editing, changes, time, act }) {
    const isDeleted = typeof row.deleted_at === 'string';
    return html`
      <tr data-selected=${isSelected || undefined} data-deleted=${isDeleted || undefined}>
        <td class="of-row is-first">
          ${isEditable &&
          html`<${Check}
            label="Select the row"
            isSquare
            isInRow
            isChecked=${isSelected}
            onChange=${() => act.select(id)}
          />`}
        </td>
        ${columns.map(
          (column) => html`<${Cell}
            key=${column.name}
            id=${id}
            column=${column}
            value=${row[column.name]}
            edited=${edits?.[column.name]}
            isActive=${active === column.name}
            editing=${active === column.name ? editing : null}
            isNew=${changes?.has(column.name) ?? false}
            time=${time}
            act=${act}
          />`,
        )}
        <td class="rest" />
        <td class="of-row is-last">
          <div>
            <${RowButton} label="Open the row" icon="open" onClick=${() => act.open(id)} />
            ${isEditable && html`<${RowButton} label="Delete the row" icon="delete" onClick=${() => act.remove(id)} />`}
          </div>
        </td>
      </tr>
    `;
  }
}
