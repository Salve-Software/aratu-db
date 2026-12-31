// What a column holds, by what the app declares or else by its type in SQL.

const KINDS = [
  [/INT/, 'integer'],
  [/CHAR|CLOB|TEXT/, 'text'],
  [/REAL|FLOA|DOUB/, 'real'],
  [/BLOB/, 'blob'],
];
const NAMES = { integer: 'integer', real: 'number', boolean: 'boolean', date: 'date', blob: 'bytes', text: 'text' };

export function kindOf({ kind, type }) {
  return kind ?? KINDS.find(([pattern]) => pattern.test(type.toUpperCase()))?.[1] ?? 'text';
}

export const nameOfKind = (column) => NAMES[kindOf(column)];

export const isNumber = (column) => ['integer', 'real'].includes(kindOf(column));

export const isBoolean = (column) => kindOf(column) === 'boolean';

// A row is changed by its key, which works for a key of one column alone.
export function keyOf(columns) {
  const keys = columns.filter(({ pk }) => pk > 0);
  return keys.length === 1 ? keys[0].name : null;
}

// An app from before 0.1.2 does not tell which ones it fills in. So it has to say itself what is missing.
export const isMade = ({ isMade, pk }) => isMade ?? pk > 0;

export const isRequired = ({ isMade, notnull, dflt_value: standard }) => isMade === false && notnull === 1 && standard === null;

// SQLite keeps a default as SQL, in which a text has quotes.
export const defaultOf = ({ dflt_value: value }) => value?.replace(/^'(.*)'$/s, '$1').replaceAll("''", "'") ?? null;

export const asText = (value) => (value === null || value === undefined ? '' : String(value));

export const isTrue = (value) => value === 1 || value === '1' || value === 'true' || value === true;
