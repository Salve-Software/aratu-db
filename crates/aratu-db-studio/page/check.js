// A box to check: round for a value, as in the lists of Aratu's apps, and square for what is selected. In a row of the grid the
// keyboard gets to it by its cell.

import { html } from './library/htm-preact.js';
import { Icon } from './icon.js';

export function Check({ label, isChecked, isPartly, isSquare, isInRow, onChange, size = 18 }) {
  return html`
    <button
      class="check"
      role="checkbox"
      aria-label=${label}
      aria-checked=${isPartly ? 'mixed' : Boolean(isChecked)}
      data-square=${isSquare || undefined}
      style=${{ '--size': `${size}px` }}
      tabindex=${isInRow ? -1 : 0}
      onClick=${onChange}
    >
      ${isPartly ? html`<i />` : isChecked && html`<${Icon} name="check" size=${size - 3} />`}
    </button>
  `;
}
