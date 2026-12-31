// A row as a form at the side: a new one, or one that is too long to read in the grid.

import { html, useRef, useState } from './library/htm-preact.js';
import { Icon } from './icon.js';
import { Told, Window } from './shell.js';
import { asText, defaultOf, isBoolean, isMade, isRequired, isTrue, nameOfKind } from './columns.js';

// An error names its column: `price` takes a number, or: NOT NULL constraint failed: tasks.title
function columnOf(message, table, columns) {
  return columns.find(({ name }) => message.includes(`\`${name}\``) || message.endsWith(`${table}.${name}`))?.name ?? null;
}

function hintOf(column, isNew) {
  if (isNew && isMade(column)) return 'made by the app';
  if (isNew && column.dflt_value !== null) return defaultOf(column);
  return column.notnull === 0 ? 'null' : '';
}

function Choice({ column, value, isNew, onChange }) {
  const standard = isNew ? defaultOf(column) : null;
  const chosen = value === '' && standard !== null ? standard : value;
  const choices = column.notnull === 0 ? ['true', 'false', ''] : ['true', 'false'];
  const isChosen = (choice) => (choice === '' || chosen === '' ? choice === chosen : isTrue(choice) === isTrue(chosen));
  return html`
    <div class="choice" role="radiogroup" aria-label=${column.name}>
      ${choices.map(
        (choice) => html`
          <button type="button" role="radio" aria-checked=${isChosen(choice)} onClick=${() => onChange(choice)}>
            ${choice || 'null'}
          </button>
        `,
      )}
    </div>
  `;
}

function Field({ column, value, isNew, isFirst, isFixed, error, onChange }) {
  const isFlag = isBoolean(column) && !isFixed;
  return html`
    <div class="form-field" data-error=${error !== null || undefined}>
      <label for=${isFlag ? undefined : `field-${column.name}`}>
        ${column.pk > 0 && html`<${Icon} name="key" size="15" />`}
        <b>${column.name}</b>
        <small>${nameOfKind(column)}${isNew && isRequired(column) ? ', required' : ''}</small>
      </label>
      ${isFlag
        ? html`<${Choice} ...${{ column, value, isNew, onChange }} />`
        : html`<textarea
            class="field"
            id=${`field-${column.name}`}
            rows="1"
            spellcheck=${false}
            readonly=${isFixed}
            autofocus=${isFirst}
            placeholder=${hintOf(column, isNew)}
            value=${value}
            onInput=${({ target }) => onChange(target.value)}
          />`}
      ${error !== null && html`<p><${Told} text=${error} /></p>`}
    </div>
  `;
}

export function RowPanel({ table, columns, keyName, row, onSave, onClose }) {
  const isNew = row === null;
  const [values, setValues] = useState({});
  const [error, setError] = useState(null);
  const form = useRef(null);
  const fields = isNew ? [...columns].sort((a, b) => Number(isMade(a)) - Number(isMade(b))) : columns;
  const isSaved = Object.keys(values).length === 0;

  function change(name, value) {
    setError(null);
    setValues((before) => {
      const { [name]: _, ...others } = before;
      return !isNew && value === asText(row[name]) ? others : { ...others, [name]: value };
    });
  }

  async function save(event) {
    event.preventDefault();
    const missing = isNew && fields.find((column) => isRequired(column) && !values[column.name]);
    if (missing) {
      setError({ column: missing.name, message: 'needs a value' });
      form.current.querySelector(`#field-${CSS.escape(missing.name)}`)?.focus();
      return;
    }
    const given = isNew ? Object.entries(values).filter(([, value]) => value !== '') : Object.entries(values);
    try {
      await onSave(Object.fromEntries(given));
      onClose();
    } catch ({ message }) {
      setError({ column: columnOf(message, table, columns), message });
    }
  }

  function onKeyDown(event) {
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) save(event);
  }

  return html`
    <${Window} className="panel" isKept=${!isSaved} onClose=${onClose}>
      <form ref=${form} onSubmit=${save} onKeyDown=${onKeyDown}>
        <header>
          <h2 tabindex="-1" autofocus=${!isNew}>${isNew ? 'New row' : keyName === null ? 'Row' : 'Edit row'}</h2>
          <span>${table}</span>
          <button type="button" class="icon-button" aria-label="Close" onClick=${onClose}><${Icon} name="close" /></button>
        </header>
        <div class="panel-fields">
          ${fields.map(
            (column, at) => html`<${Field}
              key=${column.name}
              column=${column}
              value=${values[column.name] ?? asText(row?.[column.name])}
              isNew=${isNew}
              isFirst=${isNew && at === 0}
              isFixed=${!isNew && (keyName === null || column.name === keyName)}
              error=${error?.column === column.name ? error.message : null}
              onChange=${(value) => change(column.name, value)}
            />`,
          )}
        </div>
        <footer>
          ${error && error.column === null && html`<p><${Told} text=${error.message} /></p>`}
          <button type="button" class="button" onClick=${onClose}>${isSaved && !isNew ? 'Close' : 'Cancel'}</button>
          ${(isNew || !isSaved) && html`<button class="button is-main">${isNew ? 'Add the row' : 'Save'}</button>`}
        </footer>
      </form>
    <//>
  `;
}
