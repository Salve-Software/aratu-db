// What the page says while there is no app.

import { html } from './library/htm-preact.js';

export function Welcome({ isRunning, address }) {
  const phone = address
    ? html`For a phone in your network: <code>ARATU_DB_STUDIO=${address} aratu run ios</code>`
    : html`For a phone, start the Studio with <code>aratu-db-studio --phone</code>.`;
  return html`
    <main class="welcome">
      ${isRunning
        ? html`
            <h2>Waiting for<br />an app</h2>
            <p>Run one that has the feature <code>studio</code> of aratu-db. It connects by itself.</p>
            <p>${phone}</p>
          `
        : html`
            <h2>The Studio<br />has stopped</h2>
            <p>Start it again with <code>aratu-db-studio</code>, and this page goes on.</p>
          `}
    </main>
  `;
}
