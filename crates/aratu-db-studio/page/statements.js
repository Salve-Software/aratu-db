// The SQL that the page asks for by itself. A value is a parameter, and never a part of it.

export const ROWS_OF_A_PAGE = 100;

export const quoted = (name) => `"${name.replaceAll('"', '""')}"`;

export function countsOf(tables) {
  const counts = tables.map((name, at) => `SELECT ${at} AS at, count(*) AS rows FROM ${quoted(name)}`);
  return counts.join(' UNION ALL ');
}

function searchOf(columns, search) {
  if (!search) return { where: '', params: [] };
  const matches = columns.map(({ name }) => `${quoted(name)} LIKE ?1 ESCAPE '\\'`);
  return { where: ` WHERE ${matches.join(' OR ')}`, params: [`%${search.replace(/[\\%_]/g, '\\$&')}%`] };
}

export function pageOf(table, columns, { search, order, page }) {
  const { where, params } = searchOf(columns, search);
  const by = order ? ` ORDER BY ${quoted(order.column)} ${order.isDescending ? 'DESC' : 'ASC'}` : '';
  const [limit, offset] = [params.length + 1, params.length + 2];
  return {
    sql: `SELECT * FROM ${quoted(table)}${where}${by} LIMIT ?${limit} OFFSET ?${offset}`,
    params: [...params, ROWS_OF_A_PAGE, page * ROWS_OF_A_PAGE],
  };
}

export function matchesOf(table, columns, search) {
  const { where, params } = searchOf(columns, search);
  return { sql: `SELECT count(*) AS rows FROM ${quoted(table)}${where}`, params };
}
