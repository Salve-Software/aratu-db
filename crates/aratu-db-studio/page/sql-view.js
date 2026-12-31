// SQL by hand. What was written stays in the browser, for each database.

import { html, useEffect, useRef, useState } from './library/htm-preact.js';
import { Icon } from './icon.js';
import { Menu, MenuItem } from './menu.js';
import { useShell } from './shell.js';
import { asText } from './columns.js';

const PATIENCE = 120_000;
const MOST_KEPT = 20;
const IS_MAC = navigator.platform.startsWith('Mac');
const numbers = new Intl.NumberFormat('en');
// The app sends no more rows than these, and says so in one more with this column.
const CUT = '…';

function useKept(name, standard) {
  const [value, setValue] = useState(() => JSON.parse(localStorage.getItem(name)) ?? standard);
  const keep = (value) => {
    localStorage.setItem(name, JSON.stringify(value));
    setValue(value);
  };
  return [value, keep];
}

function Result({ result }) {
  if (result.error) return html`<p class="result-error" role="alert">${result.error}</p>`;
  const last = result.rows.at(-1);
  const cut = last && CUT in last ? last[CUT] : null;
  const rows = cut ? result.rows.slice(0, -1) : result.rows;
  const names = rows.length > 0 ? Object.keys(rows[0]) : [];
  const counted = `${numbers.format(rows.length)} ${rows.length === 1 ? 'row' : 'rows'}`;
  return html`
    <div class="card">
      ${rows.length > 0 &&
      html`<div class="grid is-read">
        <table>
          <thead>
            <tr>
              ${names.map((name) => html`<th scope="col" key=${name}><div class="heading"><span>${name}</span></div></th>`)}
              <th class="rest" />
            </tr>
          </thead>
          <tbody>
            ${rows.map(
              (row, at) => html`
                <tr key=${at}>
                  ${names.map(
                    (name) => html`
                      <td key=${name} data-number=${typeof row[name] === 'number' || undefined}>
                        ${row[name] === null ? html`<i class="null">null</i>` : asText(row[name])}
                      </td>
                    `,
                  )}
                  <td class="rest" />
                </tr>
              `,
            )}
          </tbody>
        </table>
      </div>`}
      ${rows.length === 0 && html`<p class="nothing">Done. It returned no rows.</p>`}
      <footer>
        ${cut && html`<span class="hint">${cut}</span>`}
        <span class="pages">${counted} in ${numbers.format(result.time)} ms</span>
      </footer>
    </div>
  `;
}

export function SqlView({ app, name, onRun }) {
  const shell = useShell();
  const [sql, setSql] = useKept(`sql of ${name}`, 'SELECT * FROM sqlite_schema');
  const [before, setBefore] = useKept(`sql before of ${name}`, []);
  const [result, setResult] = useState(null);
  const [isRunning, setIsRunning] = useState(false);
  const field = useRef(null);
  useEffect(() => field.current.focus(), []);

  async function run() {
    const text = sql.trim();
    if (text === '' || isRunning) return;
    setIsRunning(true);
    const start = performance.now();
    try {
      const rows = await app.query(text, [], PATIENCE);
      setResult({ rows, time: Math.round(performance.now() - start) });
      setBefore([text, ...before.filter((other) => other !== text)].slice(0, MOST_KEPT));
      if (rows.length === 0) {
        shell.snap();
        onRun();
      }
    } catch (error) {
      setResult({ error: error.message });
    }
    setIsRunning(false);
  }

  function onKeyDown(event) {
    if (event.key !== 'Enter' || !(event.metaKey || event.ctrlKey)) return;
    event.preventDefault();
    run();
  }

  return html`
    <section class="content" aria-label="SQL">
      <header class="toolbar">
        <h2>SQL</h2>
        <span class="count">on ${name}</span>
        <span class="toolbar-space" />
        ${before.length > 0 &&
        html`<${Menu} label="History" button=${html`<${Icon} name="history" />History`}>
          ${(close) =>
            before.map(
              (text) => html`
                <${MenuItem} key=${text} onClick=${() => (close(), setSql(text))}><code>${text}</code><//>
              `,
            )}
        <//>`}
        <button class="button is-main" disabled=${isRunning} onClick=${run}>
          ${isRunning ? 'Runs …' : 'Run'}<kbd>${IS_MAC ? '⌘↵' : 'Ctrl ↵'}</kbd>
        </button>
      </header>
      <textarea
        class="field sql"
        id="sql"
        ref=${field}
        aria-label="SQL"
        spellcheck=${false}
        value=${sql}
        onInput=${({ target }) => setSql(target.value)}
        onKeyDown=${onKeyDown}
      />
      ${result && html`<${Result} result=${result} />`}
    </section>
  `;
}
