// The tables at the side, those of the app before those that aratu-db keeps for itself.

import { html, useState } from './library/htm-preact.js';
import { Icon } from './icon.js';
import { Menu, MenuItem } from './menu.js';
import { isInternal } from './tables.js';

const numbers = new Intl.NumberFormat('en');

function Table({ name, rows, isOpen, onOpen, onEmpty, onDrop }) {
  return html`
    <li data-open=${isOpen || undefined}>
      <button class="table-name" aria-current=${isOpen ? 'page' : undefined} title=${name} onClick=${() => onOpen(name)}>
        <span>${name}</span>
        <small>${numbers.format(rows)}</small>
      </button>
      <${Menu} label=${`More about ${name}`} className="icon-button is-small" button=${html`<${Icon} name="menu" />`}>
        ${(close) => html`
          <${MenuItem} icon="erase" isDanger onClick=${() => (close(), onEmpty(name))}>Delete all rows<//>
          ${!isInternal(name) &&
          html`<${MenuItem} icon="delete" isDanger onClick=${() => (close(), onDrop(name))}>Delete the table<//>`}
        `}
      <//>
    </li>
  `;
}

export function TableList({ tables, open, ...actions }) {
  const [search, setSearch] = useState('');
  const [showsInternal, setShowsInternal] = useState(false);
  const found = [...tables].filter(([name]) => name.toLowerCase().includes(search.trim().toLowerCase()));
  const internal = found.filter(([name]) => isInternal(name));
  const own = found.filter(([name]) => !isInternal(name));
  const isShown = showsInternal || (search !== '' && internal.length > 0) || (open !== null && isInternal(open));
  const list = (tables) => html`
    <ul>
      ${tables.map(
        ([name, rows]) => html`<${Table} key=${name} name=${name} rows=${rows} isOpen=${name === open} ...${actions} />`,
      )}
    </ul>
  `;
  return html`
    <nav class="tables" aria-label="Tables">
      <label class="field has-icon">
        <${Icon} name="search" />
        <input
          type="search"
          placeholder="Search tables"
          aria-label="Search tables"
          value=${search}
          onInput=${({ target }) => setSearch(target.value)}
        />
      </label>
      <div class="table-groups">
        ${own.length > 0 && list(own)}
        ${tables.size === 0 && html`<p class="hint">This database has no tables.</p>`}
        ${tables.size > 0 && found.length === 0 && html`<p class="hint">No table is called “${search}”.</p>`}
        ${internal.length > 0 &&
        html`
          <button class="group" aria-expanded=${isShown} onClick=${() => setShowsInternal(!isShown)}>
            <${Icon} name="next" size="14" />
            System
            <small>${internal.length}</small>
          </button>
          ${isShown && list(internal)}
        `}
      </div>
    </nav>
  `;
}
