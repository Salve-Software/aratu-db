// What the page keeps, without the page.

import assert from 'node:assert/strict';
import test from 'node:test';
import { asText, defaultOf, isMade, isRequired, keyOf, kindOf } from '../../page/columns.js';
import { foundIn } from '../../page/device.js';
import { countOf, edited } from '../../page/edits.js';
import { changesOf } from '../../page/rows.js';

const column = (more) => ({ name: 'title', type: 'TEXT', notnull: 1, dflt_value: null, pk: 0, ...more });

test('a column is what the app declares, or else what its type says', () => {
  assert.equal(kindOf(column({ type: 'INTEGER', kind: 'boolean' })), 'boolean');
  const kinds = { INTEGER: 'integer', 'VARCHAR(20)': 'text', DOUBLE: 'real', BLOB: 'blob', '': 'text' };
  for (const [type, kind] of Object.entries(kinds)) assert.equal(kindOf(column({ type })), kind);
});

test('rows are changed by a key of one column alone', () => {
  assert.equal(keyOf([column({ name: 'id', pk: 1 }), column()]), 'id');
  assert.equal(keyOf([column({ name: 'a', pk: 1 }), column({ name: 'b', pk: 2 })]), null);
  assert.equal(keyOf([column()]), null);
});

test('a new row needs what neither the app nor the table fills in', () => {
  const told = (more) => column({ isMade: false, ...more });
  assert.ok(isRequired(told()));
  assert.ok(isRequired(told({ pk: 1 })));
  for (const more of [{ notnull: 0 }, { dflt_value: '0' }, { isMade: true }]) assert.ok(!isRequired(told(more)));
});

test('an app that does not tell what it fills in is asked', () => {
  assert.ok(!isRequired(column()));
  assert.ok(isMade(column({ pk: 1 })));
});

test('a default is shown as its value', () => {
  assert.equal(defaultOf(column({ dflt_value: "'it''s open'" })), "it's open");
  assert.equal(defaultOf(column({ dflt_value: '1' })), '1');
  assert.equal(defaultOf(column()), null);
});

test('null is an empty text', () => {
  assert.deepEqual([null, undefined, 0, false, 'a'].map(asText), ['', '', '0', 'false', 'a']);
});

test('a value that is typed back is no edit', () => {
  const none = new Map();
  const one = edited(none, 'a', 'title', 'Bread', 'Milk');
  const two = edited(one, 'a', 'size', '3', '');
  assert.deepEqual([countOf(none), countOf(one), countOf(two)], [0, 1, 2]);
  assert.deepEqual(two.get('a'), { title: 'Bread', size: '3' });
  assert.deepEqual(edited(one, 'a', 'title', 'Milk', 'Milk'), none);
});

test('new values are told from those that were there', () => {
  const before = [{ id: 1, title: 'Milk', size: 1 }, { id: 2, title: 'Eggs', size: 1 }];
  const after = [{ id: 2, title: 'Eggs', size: 5 }, { id: 3, title: 'Tea', size: 1 }, { id: 1, title: 'Milk', size: 1 }];
  const changes = changesOf(before, after, 'id');
  assert.deepEqual([...changes], [[2, new Set(['size'])], [3, new Set(['id', 'title', 'size'])]]);
  assert.equal(changesOf(null, after, 'id').size, 0);
  assert.equal(changesOf(before, after, null).size, 0);
});

test('an app is found again after a reload, and no other one takes its place', () => {
  const phone = { id: '1', dbName: 'app.db', platform: 'ios' };
  const tablet = { id: '2', dbName: 'app.db', platform: 'android' };
  const again = { ...phone, id: '3' };
  assert.equal(foundIn([tablet, phone], phone), phone);
  assert.equal(foundIn([tablet, again], phone), again);
  assert.equal(foundIn([tablet], phone), null);
});
