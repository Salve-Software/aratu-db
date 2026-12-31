// A button with a menu. The browser puts it over everything else, and closes it by a click beside it or by Escape.

import { html, useRef, useState } from './library/htm-preact.js';
import { Icon } from './icon.js';

const GAP = 6;
const LEAST_SPACE = 240;

let menus = 0;

// It opens below its button, or above it if there is too little space.
function placeAt(menu, button, side) {
  const { top, bottom, left, right } = button.getBoundingClientRect();
  const isAbove = innerHeight - bottom < LEAST_SPACE && top > innerHeight - bottom;
  Object.assign(menu.style, {
    top: isAbove ? 'auto' : `${bottom + GAP}px`,
    bottom: isAbove ? `${innerHeight - top + GAP}px` : 'auto',
    left: side === 'left' ? `${left}px` : 'auto',
    right: side === 'right' ? `${innerWidth - right}px` : 'auto',
  });
}

export function Menu({ label, className = 'button', button, side = 'right', children }) {
  const [isOpen, setIsOpen] = useState(false);
  const id = useRef(null);
  id.current ??= `menu-${(menus += 1)}`;
  const opener = useRef(null);
  const menu = useRef(null);
  return html`
    <button class=${className} ref=${opener} popovertarget=${id.current} aria-label=${label} aria-expanded=${isOpen}>
      ${button}
    </button>
    <div
      class="menu"
      id=${id.current}
      ref=${menu}
      popover="auto"
      onBeforeToggle=${({ newState }) => newState === 'open' && placeAt(menu.current, opener.current, side)}
      onToggle=${({ newState }) => setIsOpen(newState === 'open')}
    >
      ${isOpen && children(() => menu.current.hidePopover())}
    </div>
  `;
}

export function MenuItem({ icon, isChosen, isDanger, onClick, children }) {
  return html`
    <button
      class="menu-item"
      aria-current=${isChosen || undefined}
      data-danger=${isDanger || undefined}
      onClick=${onClick}
    >
      ${icon && html`<${Icon} name=${icon} size="17" />`}
      <span>${children}</span>
      ${isChosen && html`<${Icon} name="check" size="16" />`}
    </button>
  `;
}
