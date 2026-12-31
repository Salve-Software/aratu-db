// The top of the page: the brand, the app that is looked at, and what is not about one table.

import { html, useEffect, useState } from './library/htm-preact.js';
import { Icon } from './icon.js';
import { Menu, MenuItem } from './menu.js';
import { isPhone, platformOf } from './device.js';

const KEPT = 'appearance';
const numbers = new Intl.NumberFormat('en');

const iconOf = (device) => (isPhone(device) ? 'phone' : 'computer');

function useAppearance() {
  const system = matchMedia('(prefers-color-scheme: dark)');
  const [chosen, setChosen] = useState(localStorage.getItem(KEPT));
  const [isDark, setIsDark] = useState(system.matches);
  useEffect(() => {
    const listen = () => setIsDark(system.matches);
    system.addEventListener('change', listen);
    return () => system.removeEventListener('change', listen);
  }, []);
  const appearance = chosen || (isDark ? 'dark' : 'light');
  const other = appearance === 'dark' ? 'light' : 'dark';
  function turn() {
    localStorage.setItem(KEPT, other);
    document.documentElement.dataset.appearance = other;
    setChosen(other);
  }
  return [other, turn];
}

function Devices({ devices, device, isConnected, onChoose }) {
  const name = html`
    <i class="dot" data-lost=${!isConnected || undefined} />
    <${Icon} name=${iconOf(device)} />
    <b>${device.dbName}</b>
    <span>${isConnected ? platformOf(device) : 'connects again …'}</span>
  `;
  if (devices.length < 2) return html`<div class="device">${name}</div>`;
  return html`
    <${Menu} label="Choose an app" className="device" side="left" button=${html`${name}<${Icon} name="down" size="16" />`}>
      ${(close) =>
        devices.map((other) => {
          const choose = () => (close(), onChoose(other));
          const isChosen = other.id === device.id;
          return html`<${MenuItem} key=${other.id} icon=${iconOf(other)} isChosen=${isChosen} onClick=${choose}>
            ${other.dbName} <small>${platformOf(other)}</small>
          <//>`;
        })}
    <//>
  `;
}

export function Header({ devices, device, isConnected, waiting, isSqlOpen, onChoose, onOpenSql, onOpenWaiting }) {
  const [other, turn] = useAppearance();
  return html`
    <header class="header">
      <h1>aratu db <span>studio</span></h1>
      ${device && html`<${Devices} ...${{ devices, device, isConnected, onChoose }} />`}
      ${waiting > 0 &&
      html`<button class="glass-button" onClick=${onOpenWaiting}>
        <${Icon} name="send" />${numbers.format(waiting)} ${waiting === 1 ? 'change waits' : 'changes wait'} for the server
      </button>`}
      <div class="header-end">
        ${device &&
        html`<button class="glass-button" aria-pressed=${isSqlOpen} onClick=${onOpenSql}><${Icon} name="sql" />SQL</button>`}
        <button class="glass-button is-round" aria-label=${`${other} colors`} onClick=${turn}>
          <${Icon} name=${other} />
        </button>
      </div>
    </header>
  `;
}
