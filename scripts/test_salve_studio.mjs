#!/usr/bin/env node
// Opens an app in the published Studio of `react-native-salve-db`, and asks it what the page asks. Port 7377 has to be free.
//
//     node scripts/test_salve_studio.mjs [<folder of a Studio>]
//
// Without a folder it is installed into one that is deleted afterwards.

import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const PACKAGE = '@salve-software/salve-db-studio';
const TEST = ['test', '--quiet', '--package', 'aratu-db', '--all-features', '--test', 'studio'];
const SECONDS = 6;

function installed(folder) {
  execFileSync('npm', ['install', '--no-audit', '--no-fund', '--ignore-scripts', '--prefix', folder, PACKAGE]);
  return join(folder, 'node_modules', PACKAGE);
}

// The page as the app sees it: a socket that says that it is a browser, and commands with a number.
class Page {
  #socket = new WebSocket('ws://localhost:7377');
  #waiting = new Map();
  #number = 0;
  changes = [];

  constructor() {
    this.device = new Promise((found) => {
      this.#socket.onmessage = ({ data }) => {
        const message = JSON.parse(data);
        if (message.type === 'devices' && message.devices.length > 0) found(message.devices[0]);
        if (message.type === 'change') this.changes.push(...message.tables);
        this.#waiting.get(message.id)?.(message);
      };
    });
    this.#socket.onopen = () => this.#socket.send(JSON.stringify({ role: 'browser' }));
  }

  async ask(type, asked = {}) {
    const { id: deviceId } = await this.device;
    const id = String((this.#number += 1));
    const answer = new Promise((answered) => this.#waiting.set(id, answered));
    this.#socket.send(JSON.stringify({ id, type, deviceId, ...asked }));
    const { ok, result, error } = await answer;
    if (!ok) throw new Error(error);
    return result;
  }

  close() {
    this.#socket.close();
  }
}

async function look(page) {
  const { platform, dbName } = await page.device;
  assert.equal(dbName, 'studio.db');
  const tables = (await page.ask('listTables')).map(({ name }) => name);
  assert.ok(tables.includes('tasks') && tables.includes('_aratu_db_queue'));
  const table = 'tasks';
  const key = (await page.ask('tableInfo', { table })).find(({ pk }) => pk > 0).name;
  const rows = () => page.ask('queryRows', { table, limit: 51, offset: 0 });
  const [milk, bread] = await rows();
  assert.deepEqual([milk.title, milk.is_done, bread.is_done], ['Milk', 1, 0]);

  await page.ask('insertRow', { table, values: { title: 'Eggs' } });
  await page.ask('updateRow', { table, primaryKey: key, primaryKeyValue: milk[key], values: { title: 'Oat milk' } });
  await page.ask('deleteRow', { table, primaryKey: key, primaryKeyValue: bread[key] });
  assert.deepEqual((await rows()).map(({ title }) => title), ['Oat milk', 'Butter', 'Eggs']);
  assert.ok(page.changes.includes('tasks'));
  await assert.rejects(page.ask('dropTable', { table: '_aratu_db' }), /internal tables/);

  const [{ waiting }] = await page.ask('execute', { sql: 'SELECT count(*) AS waiting FROM _aratu_db_queue' });
  console.log(`${dbName} on ${platform}: ${tables.length} tables, and ${waiting} changes wait for the server`);
}

const folder = mkdtempSync(join(tmpdir(), 'aratu-db-studio-'));
try {
  const place = resolve(process.argv[2] ?? installed(folder));
  execFileSync('cargo', [...TEST, '--no-run'], { stdio: 'inherit' });
  const { StudioServer } = createRequire(import.meta.url)(join(place, 'dist/server.js'));
  const studio = new StudioServer().listen(7377);
  const app = spawn('cargo', TEST, { env: { ...process.env, STUDIO_SECONDS: SECONDS }, stdio: 'inherit' });
  const ended = new Promise((over) => app.on('exit', over));
  const page = new Page();
  const tooLate = new Promise((_, failed) => setTimeout(() => failed(new Error('no app came')), SECONDS * 1000).unref());
  await Promise.race([look(page), tooLate]);
  page.close();
  await ended;
  studio.close();
} finally {
  rmSync(folder, { recursive: true });
}
process.exit(0);
