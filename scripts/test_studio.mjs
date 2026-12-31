#!/usr/bin/env node
// Opens an app in the Studio, and uses its page like somebody who develops that app. It needs a Mac, as Aratu has no sockets on
// Linux, with Chrome, and port 7377 has to be free.
//
//     node scripts/test_studio.mjs

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { Browser } from './browser.mjs';

const TEST = ['test', '--quiet', '--package', 'aratu-db', '--all-features', '--test', 'studio'];
// The machines of the pipeline are slower, and the app stays for as long as this says.
const SECONDS = process.env.CI ? 40 : 12;

const tables = () => [...document.querySelectorAll('.table-name span')].map((name) => name.textContent);
const heading = () => document.querySelector('h2')?.textContent;
const message = () => document.querySelector('.message span')?.textContent;
const focus = () => document.activeElement.id;
const edited = () => document.querySelectorAll('td[data-edited]').length;
const device = () => document.querySelector('.device')?.textContent.replace(/\s+/g, ' ').trim();
const waiting = () => Number.parseInt(document.querySelector('.device ~ .glass-button')?.textContent);

// The rows as somebody sees them: a value of true or false is a round box.
function rows() {
  const names = [...document.querySelectorAll('.grid .heading span')].map((name) => name.textContent);
  return [...document.querySelectorAll('.grid tbody tr')].map((row) => {
    const values = [...row.querySelectorAll('td:not(.of-row, .rest)')].map((cell) => {
      const box = cell.querySelector('.check');
      return box ? box.getAttribute('aria-checked') : cell.textContent;
    });
    return Object.fromEntries(names.map((name, at) => [name, values[at]]));
  });
}

const titled = (...titles) => (rows) => rows.map(({ title }) => title).join() === titles.join();

async function look(page) {
  await page.until(device, (name) => name?.includes('studio.db'), 'the app does not show');
  assert.deepEqual(await page.run(tables), ['tasks']);
  const [milk, bread] = await page.until(rows, titled('Milk', 'Bread', 'Butter'), 'the rows do not show');
  assert.deepEqual([milk.is_done, bread.is_done, milk.size], ['true', 'false', 'null']);
  const before = await page.run(waiting);

  await page.click('.grid td', 'Milk', 2);
  await page.type('Oat milk');
  await page.press('Enter');
  await page.click('.grid td', 'null', 2);
  await page.type('large');
  await page.press('Enter');
  await page.click('.bar button', 'Save');
  await page.until(message, (text) => text === 'size takes a whole number', 'a wrong value is not refused');
  await page.click('.bar button', 'Discard');
  await page.click('.grid td', 'Milk', 2);
  await page.type('Oat milk');
  await page.press('Enter');
  await page.click('.bar button', 'Save');
  await page.until(edited, (count) => count === 0, 'the change is not saved');
  await page.until(rows, titled('Oat milk', 'Bread', 'Butter'), 'the change does not show');

  await page.click('.toolbar button', 'New row');
  await page.until(focus, (id) => id === 'field-title', 'the first field has not the focus');
  await page.type('Eggs');
  await page.click('.panel button', 'Add the row');
  const [eggs] = (await page.until(rows, titled('Oat milk', 'Bread', 'Butter', 'Eggs'), 'the new row does not show')).slice(-1);
  assert.match(eggs.id, /^[\da-f-]{36}$/);
  assert.match(eggs.updated_at, /^\d{4}-.*Z$/);

  await page.click('.grid tr:nth-child(2) .is-first .check');
  await page.click('.bar button', 'Delete');
  await page.click('.question button', 'Delete');
  await page.until(rows, titled('Oat milk', 'Butter', 'Eggs'), 'the row is still there');
  assert.ok((await page.until(waiting, (count) => count > before, 'nothing waits for the server')) > 0);

  await page.click('.header button', 'SQL');
  await page.until(focus, (id) => id === 'sql', 'the field for SQL has not the focus');
  await page.run(() => document.activeElement.select());
  await page.type('SELECT count(*) AS tasks, max(title) AS last FROM tasks');
  await page.click('.toolbar button', 'Run');
  await page.until(rows, ([row]) => row?.tasks === '3' && row.last === 'Oat milk', 'the SQL does not run');
}

execFileSync('cargo', ['build', '--quiet', '--package', 'aratu-db-studio'], { stdio: 'inherit' });
execFileSync('cargo', [...TEST, '--no-run'], { stdio: 'inherit' });
const studio = spawn('target/debug/aratu-db-studio', ['--no-browser'], { stdio: 'inherit' });
const app = spawn('cargo', TEST, { env: { ...process.env, STUDIO_SECONDS: SECONDS }, stdio: ['ignore', 'ignore', 'inherit'] });
const ended = once(app, 'exit');
let page;
try {
  page = await Browser.open('http://localhost:7377');
  await look(page);
  await ended;
  await page.until(heading, (text) => text?.startsWith('Waiting for'), 'the page does not wait for the next app');
  assert.deepEqual(page.errors, []);
  console.log('the Studio shows an app, and changes its rows');
} finally {
  studio.kill();
  await page?.close();
  await ended;
}
