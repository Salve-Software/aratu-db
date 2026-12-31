// What is above the rows of a table: its name, a search, which columns are shown, and a new row.

import { html, useEffect, useState } from './library/htm-preact.js';
import { Check } from './check.js';
import { Icon } from './icon.js';
import { Menu } from './menu.js';

const A_WORD = 250;

function Search({ onSearch }) {
  const [text, setText] = useState('');
  useEffect(() => {
    const timer = setTimeout(() => onSearch(text.trim()), A_WORD);
    return () => clearTimeout(timer);
  }, [text]);
  return html`
    <label class="field has-icon">
      <${Icon} name="search" />
      <input
        type="search"
        placeholder="Search rows"
        aria-label="Search rows"
        value=${text}
        onInput=${({ target }) => setText(target.value)}
      />
    </label>
  `;
}

function Columns({ columns, hidden, onToggle }) {
  const shown = columns.length - hidden.size;
  const label = hidden.size > 0 ? `${shown} of ${columns.length}` : 'Columns';
  return html`
    <${Menu} label="Columns" button=${html`<${Icon} name="columns" />${label}`}>
      ${() =>
        columns.map(
          ({ name }) => html`
            <label class="menu-item" key=${name}>
              <${Check} label=${name} isSquare isChecked=${!hidden.has(name)} onChange=${() => onToggle(name)} />
              <span>${name}</span>
            </label>
          `,
        )}
    <//>
  `;
}

export function Toolbar({ table, count, columns, hidden, onSearch, onToggle, onRefresh, onNew }) {
  return html`
    <header class="toolbar">
      <h2>${table}</h2>
      <span class="count">${count}</span>
      <${Search} onSearch=${onSearch} />
      <${Columns} columns=${columns} hidden=${hidden} onToggle=${onToggle} />
      <button class="button is-round" aria-label="Refresh" onClick=${onRefresh}><${Icon} name="refresh" /></button>
      <button class="button is-main" onClick=${onNew}><${Icon} name="plus" />New row</button>
    </header>
  `;
}
