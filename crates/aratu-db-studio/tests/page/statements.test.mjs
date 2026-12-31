// The SQL of the page, run by SQLite.

import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';
import { ROWS_OF_A_PAGE, countsOf, matchesOf, pageOf, quoted } from '../../page/statements.js';

const COLUMNS = ['id', 'the "title"', 'size'].map((name) => ({ name }));
const ALL = { search: '', order: null, page: 0 };

function database(...titles) {
  const database = new DatabaseSync(':memory:');
  database.exec('CREATE TABLE "my ""tasks""" (id INTEGER PRIMARY KEY, "the ""title""" TEXT, size INTEGER)');
  const insert = database.prepare('INSERT INTO "my ""tasks""" ("the ""title""", size) VALUES (?, ?)');
  titles.forEach((title, at) => insert.run(title, at));
  return database;
}

const TABLE = 'my "tasks"';

function titles(database, view) {
  const { sql, params } = pageOf(TABLE, COLUMNS, { ...ALL, ...view });
  return database.prepare(sql).all(...params).map((row) => row['the "title"']);
}

test('a name keeps its quotes', () => {
  assert.equal(quoted('my "tasks"'), '"my ""tasks"""');
});

test('a page follows the one before it', () => {
  const many = database(...Array.from({ length: ROWS_OF_A_PAGE + 5 }, (_, at) => `task ${at}`));
  assert.equal(titles(many, {}).length, ROWS_OF_A_PAGE);
  assert.deepEqual(titles(many, { page: 1 }), [0, 1, 2, 3, 4].map((at) => `task ${ROWS_OF_A_PAGE + at}`));
});

test('rows are in the order of a column, both ways', () => {
  const tasks = database('Milk', 'Bread', 'Eggs');
  assert.deepEqual(titles(tasks, { order: { column: 'the "title"', isDescending: false } }), ['Bread', 'Eggs', 'Milk']);
  assert.deepEqual(titles(tasks, { order: { column: 'size', isDescending: true } }), ['Eggs', 'Bread', 'Milk']);
});

test('a search looks into every column, and at letters alone', () => {
  const tasks = database('Milk', '100% juice', 'under_score', 'back\\slash', "it's");
  assert.deepEqual(titles(tasks, { search: 'mil' }), ['Milk']);
  assert.deepEqual(titles(tasks, { search: '%' }), ['100% juice']);
  assert.deepEqual(titles(tasks, { search: '_' }), ['under_score']);
  assert.deepEqual(titles(tasks, { search: '\\' }), ['back\\slash']);
  assert.deepEqual(titles(tasks, { search: "'" }), ["it's"]);
  assert.deepEqual(titles(tasks, { search: '3' }), ['under_score', 'back\\slash']);
});

test('the matches of a search are counted', () => {
  const tasks = database('Milk', 'Oat milk', 'Eggs');
  const { sql, params } = matchesOf(TABLE, COLUMNS, 'milk');
  assert.equal(tasks.prepare(sql).get(...params).rows, 2);
});

test('all tables are counted at once', () => {
  const tasks = database('Milk', 'Eggs');
  tasks.exec('CREATE TABLE empty (id)');
  const counts = tasks.prepare(countsOf(['empty', TABLE])).all();
  assert.deepEqual(counts.map(({ at, rows }) => [at, rows]), [[0, 0], [1, 2]]);
});
