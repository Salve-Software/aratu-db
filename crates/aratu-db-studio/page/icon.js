// The icons, drawn as lines in a square of 20.

import { html } from './library/htm-preact.js';

const PATHS = {
  back: 'M12 5l-5 5 5 5',
  check: 'M5 10.5l3.3 3.3L15 7',
  close: 'M5.5 5.5l9 9M14.5 5.5l-9 9',
  columns: 'M3.5 4.5h13v11h-13zM8 4.5v11M12.2 4.5v11',
  computer: 'M4.5 5h11v7.5h-11zM2.5 15.5h15',
  dark: 'M16 12.2A6.6 6.6 0 0 1 7.8 4a6.6 6.6 0 1 0 8.2 8.2z',
  delete: 'M4 6h12M8 6V4h4v2M5.6 6l.7 10h7.4l.7-10M8.6 9v4M11.4 9v4',
  down: 'M5.5 8l4.5 4.5L14.5 8',
  erase: 'M4 11.6l6.6-7.1 5.2 4.9-6 6.4H7.2zM7.6 7.8l5.2 4.8M9 15.8h7',
  history: 'M4.2 10a5.8 5.8 0 1 0 1.9-4.3L4 7.6M4 4v3.6h3.6M10 7v3.2l2.2 1.4',
  key: 'M6.7 6.8a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 0 0 0-6.4zM9.9 10h7M16.4 10v3M13.4 10v2.2',
  light:
    'M10 6.7a3.3 3.3 0 1 0 0 6.6 3.3 3.3 0 0 0 0-6.6zM10 2.6v1.3M10 16.1v1.3M2.6 10h1.3M16.1 10h1.3' +
    'M4.8 4.8l.9.9M14.3 14.3l.9.9M15.2 4.8l-.9.9M5.7 14.3l-.9.9',
  menu:
    'M4.4 10a.4.4 0 1 0 .8 0 .4.4 0 1 0-.8 0M9.6 10a.4.4 0 1 0 .8 0 .4.4 0 1 0-.8 0' +
    'M14.8 10a.4.4 0 1 0 .8 0 .4.4 0 1 0-.8 0',
  next: 'M8 5l5 5-5 5',
  open: 'M8 4.2H4.2V8M12 15.8h3.8V12M4.6 4.6l4.2 4.2M15.4 15.4l-4.2-4.2',
  phone: 'M6.2 2.8h7.6v14.4H6.2zM9 14.8h2',
  plus: 'M10 4.5v11M4.5 10h11',
  refresh: 'M16 10a6 6 0 1 1-1.8-4.3L16 7.4M16 3.8v3.6h-3.6',
  search: 'M8.8 3.8a5 5 0 1 0 0 10 5 5 0 0 0 0-10zM12.5 12.5l4 4',
  send: 'M10 16V9.2M7 11.8l3-3 3 3M5.8 13.6a3.3 3.3 0 0 1 .4-6.5 4.2 4.2 0 0 1 8 .8 2.9 2.9 0 0 1 .2 5.7',
  sql: 'M4.5 6l4 4-4 4M10.5 14.5h5',
  table: 'M3.5 4.5h13v11h-13zM3.5 8.3h13M8.4 8.3v7.2',
  up: 'M5.5 12L10 7.5l4.5 4.5',
};

export function Icon({ name, size = 18 }) {
  return html`
    <svg class="icon" width=${size} height=${size} viewBox="0 0 20 20" aria-hidden="true">
      <path d=${PATHS[name]} />
    </svg>
  `;
}
