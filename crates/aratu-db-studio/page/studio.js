// The whole page: a yellow ground with the claw, and over it a sheet with the database once an app is there.

import { html, useEffect, useRef, useState } from './library/htm-preact.js';
import { Claw } from './claw.js';
import { useDevice } from './device.js';
import { Header } from './header.js';
import { ShellProvider, useShell } from './shell.js';
import { SqlView } from './sql-view.js';
import { TableList } from './table-list.js';
import { TableView } from './table-view.js';
import { isInternal, useTables } from './tables.js';
import { Welcome } from './welcome.js';

const QUEUE = '_aratu_db_queue';
const SQL = '#sql';
const TABLE = '#table/';

// The address says what is open, so that a reload and the way back of the browser find it.
function usePlace() {
  const [hash, setHash] = useState(location.hash);
  const before = useRef('');
  useEffect(() => {
    const listen = () => setHash(location.hash);
    addEventListener('hashchange', listen);
    return () => removeEventListener('hashchange', listen);
  }, []);
  const isSql = hash === SQL;
  if (!isSql) before.current = hash;
  return {
    isSql,
    table: hash.startsWith(TABLE) ? decodeURIComponent(hash.slice(TABLE.length)) : null,
    openTable: (name) => (location.hash = TABLE + encodeURIComponent(name)),
    turnSql: () => (location.hash = isSql ? before.current : SQL),
  };
}

function Database({ device, app, tables, place, onReload }) {
  const shell = useShell();
  const first = [...tables.keys()].find((name) => !isInternal(name)) ?? null;
  const named = tables.has(place.table) ? place.table : first;
  const open = place.isSql ? null : named;

  async function ask(type, table, question, done) {
    if (!(await shell.confirm({ ...question, text: 'The app cannot bring its rows back.' }))) return;
    await app.ask(type, { table }).then(() => shell.tell(done), shell.fail);
    onReload();
  }
  function onEmpty(name) {
    const question = { title: `Delete all rows of ${name}?`, action: 'Delete all rows' };
    ask('truncateTable', name, question, `Deleted all rows of ${name}`);
  }
  function onDrop(name) {
    const question = { title: `Delete the table ${name}?`, action: 'Delete the table' };
    ask('dropTable', name, question, `Deleted the table ${name}`);
  }

  return html`
    <${TableList} tables=${tables} open=${open} onOpen=${place.openTable} onEmpty=${onEmpty} onDrop=${onDrop} />
    ${place.isSql && html`<${SqlView} key=${device.dbName} app=${app} name=${device.dbName} onRun=${onReload} />`}
    ${open && html`<${TableView} key=${open} app=${app} table=${open} total=${tables.get(open)} />`}
  `;
}

function Page({ snaps }) {
  const shell = useShell();
  const place = usePlace();
  const { isRunning, devices, address, device, isConnected, app, choose } = useDevice();
  const [tables, reload] = useTables(app, device?.dbName, shell.failUnlessGone);
  const [isOpen, setIsOpen] = useState(false);

  useEffect(() => {
    if (!device) setIsOpen(false);
    else if (tables) setIsOpen(true);
  }, [device, tables]);
  useEffect(() => {
    if (isOpen) shell.snap();
  }, [isOpen]);
  useEffect(() => {
    document.title = device ? `${place.table ?? device.dbName} – Aratu DB Studio` : 'Aratu DB Studio';
  }, [place.table, device]);

  return html`
    <div class="studio" data-open=${isOpen || undefined}>
      <div class="claw-place is-large"><${Claw} snaps=${snaps} waits=${!isOpen && isRunning} /></div>
      <div class="claw-place is-small"><${Claw} snaps=${snaps} /></div>
      <${Header}
        ...${{ devices, isConnected }}
        device=${isOpen ? device : null}
        waiting=${tables?.get(QUEUE) ?? 0}
        isSqlOpen=${place.isSql}
        onChoose=${choose}
        onOpenSql=${place.turnSql}
        onOpenWaiting=${() => place.openTable(QUEUE)}
      />
      ${!isOpen && html`<${Welcome} isRunning=${isRunning} address=${address} />`}
      <div class="sheet">
        ${isOpen && tables && html`<${Database} key=${device.dbName} ...${{ device, app, tables, place }} onReload=${reload} />`}
      </div>
    </div>
  `;
}

export function Studio() {
  const [snaps, setSnaps] = useState(0);
  return html`<${ShellProvider} onSnap=${() => setSnaps((before) => before + 1)}><${Page} snaps=${snaps} /><//>`;
}
