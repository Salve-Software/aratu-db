// One table: its rows, and what can be done with them.

import { html, useEffect, useMemo, useState } from './library/htm-preact.js';
import { Selected, Unsaved } from './bars.js';
import { Grid } from './grid.js';
import { Icon } from './icon.js';
import { RowPanel } from './row-panel.js';
import { Toolbar } from './toolbar.js';
import { asText, keyOf } from './columns.js';
import { countOf, useEdits } from './edits.js';
import { useRows } from './rows.js';
import { useShell } from './shell.js';
import { ROWS_OF_A_PAGE } from './statements.js';

const numbers = new Intl.NumberFormat('en');

const rowsAs = (count) => `${numbers.format(count)} ${count === 1 ? 'row' : 'rows'}`;

function toggled(set, item) {
  const next = new Set(set);
  if (!next.delete(item)) next.add(item);
  return next;
}

function nextOrder(order, column) {
  if (order?.column !== column) return { column, isDescending: false };
  return order.isDescending ? null : { column, isDescending: true };
}

function Pages({ page, count, onPage }) {
  const first = page * ROWS_OF_A_PAGE;
  const last = Math.min(first + ROWS_OF_A_PAGE, count);
  const shown = count === 0 ? '0' : `${numbers.format(first + 1)} – ${numbers.format(last)}`;
  return html`
    <div class="pages">
      <button class="icon-button" aria-label="Previous page" disabled=${page === 0} onClick=${() => onPage(page - 1)}>
        <${Icon} name="back" />
      </button>
      <span>${shown} of ${numbers.format(count)}</span>
      <button class="icon-button" aria-label="Next page" disabled=${last >= count} onClick=${() => onPage(page + 1)}>
        <${Icon} name="next" />
      </button>
    </div>
  `;
}

function Rows({ app, table, total, columns }) {
  const shell = useShell();
  const [view, setView] = useState({ search: '', order: null, page: 0 });
  const [hidden, setHidden] = useState(new Set());
  const [selected, setSelected] = useState(new Set());
  const [panel, setPanel] = useState(null);
  const key = useMemo(() => keyOf(columns), [columns]);
  const visible = useMemo(() => columns.filter(({ name }) => !hidden.has(name)), [columns, hidden]);
  const show = (change) => setView((before) => ({ ...before, page: 0, ...change }));

  const [read, reload] = useRows(app, table, columns, key, view, shell.failUnlessGone);
  const change = (id, values) => app.ask('updateRow', { table, primaryKey: key, primaryKeyValue: id, values });
  const { edits, edit, forget, saveAll } = useEdits(change, reload, shell.fail);

  const { rows } = read;
  const count = read.matches ?? total;
  const rowOf = (id) => (key === null ? rows[id] : rows.find((row) => row[key] === id));
  const isAllSelected = rows?.length > 0 && rows.every((row) => selected.has(row[key]));

  useEffect(() => {
    if (view.page > 0 && view.page * ROWS_OF_A_PAGE >= count) show({ page: Math.ceil(count / ROWS_OF_A_PAGE) - 1 });
  }, [count]);

  async function save() {
    if (await saveAll()) shell.snap();
  }

  async function saveRow(values) {
    if (panel.row) await change(panel.row[key], values);
    else await app.ask('insertRow', { table, values });
    shell.snap();
    reload();
  }

  async function remove(ids) {
    const [title, it] = ids.length === 1 ? ['Delete this row?', 'it'] : [`Delete ${ids.length} rows?`, 'them'];
    if (!(await shell.confirm({ title, text: `The app cannot bring ${it} back.`, action: 'Delete' }))) return;
    const deletes = ids.map((id) => app.ask('deleteRow', { table, primaryKey: key, primaryKeyValue: id }));
    await Promise.all(deletes).then(() => shell.tell(`Deleted ${rowsAs(ids.length)}`), shell.fail);
    setSelected(new Set());
    forget(ids);
    reload();
  }

  return html`
    <section class="content" aria-label=${table}>
      <${Toolbar}
        table=${table}
        count=${rowsAs(total)}
        columns=${columns}
        hidden=${hidden}
        onSearch=${(search) => search !== view.search && show({ search })}
        onToggle=${(name) => setHidden(toggled(hidden, name))}
        onRefresh=${reload}
        onNew=${() => setPanel({ row: null })}
      />
      <div class="card">
        ${rows &&
        html`<${Grid}
          columns=${visible}
          rows=${rows}
          keyName=${key}
          edits=${edits}
          selected=${selected}
          read=${read}
          order=${view.order}
          onOrder=${(column) => show({ order: nextOrder(view.order, column) })}
          onEdit=${(id, { name }, text) => edit(id, name, text, asText(rowOf(id)?.[name]))}
          onSelect=${(id) => setSelected(toggled(selected, id))}
          onSelectAll=${() => setSelected(new Set(isAllSelected ? [] : rows.map((row) => row[key])))}
          onOpen=${(id) => setPanel({ row: rowOf(id) })}
          onRemove=${(id) => remove([id])}
        />`}
        ${rows?.length === 0 && html`<p class="nothing">${view.search ? 'No row has this text.' : 'This table has no rows.'}</p>`}
        <footer>
          ${key === null && html`<span class="hint">Its rows have no key of one column, so they can only be read here.</span>`}
          <${Pages} page=${view.page} count=${count} onPage=${(page) => show({ page })} />
        </footer>
      </div>
      <div class="bars">
        ${edits.size > 0 &&
        html`<${Unsaved} count=${countOf(edits)} onDiscard=${() => forget()} onSave=${save} />`}
        ${selected.size > 0 &&
        html`<${Selected}
          text=${`${rowsAs(selected.size)} selected`}
          onClear=${() => setSelected(new Set())}
          onDelete=${() => remove([...selected])}
        />`}
      </div>
      ${panel &&
      html`<${RowPanel}
        table=${table}
        columns=${columns}
        keyName=${key}
        row=${panel.row}
        onSave=${saveRow}
        onClose=${() => setPanel(null)}
      />`}
    </section>
  `;
}

export function TableView({ app, table, total }) {
  const shell = useShell();
  const [columns, setColumns] = useState(null);
  useEffect(() => {
    let isOver = false;
    app.ask('tableInfo', { table }).then((columns) => !isOver && setColumns(columns), shell.failUnlessGone);
    return () => (isOver = true);
  }, [app]);
  return columns ? html`<${Rows} ...${{ app, table, total, columns }} />` : html`<section class="content" />`;
}
