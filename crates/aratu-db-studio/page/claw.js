// The claw of Aratu. It snaps when an app comes and when something is saved.

import { html, useEffect, useRef } from './library/htm-preact.js';

const BLADES = Array.from({ length: 20 }, (_, at) => 20 - at);
const SNAP = [
  { '--open': 0, scale: 1, easing: 'ease-out' },
  { '--open': 64, scale: 1, offset: 0.38, easing: 'ease-in' },
  { '--open': 0, scale: 1, offset: 0.54, easing: 'ease-out' },
  { '--open': 0, scale: 1.05, offset: 0.66, easing: 'ease-in-out' },
  { '--open': 0, scale: 0.988, offset: 0.82, easing: 'ease-in-out' },
  { '--open': 0, scale: 1 },
];

export function Claw({ snaps, waits }) {
  const claw = useRef(null);
  useEffect(() => {
    const isStill = matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (snaps > 0 && !isStill) claw.current.animate(SNAP, 520);
  }, [snaps]);
  return html`
    <div class="claw" ref=${claw} data-waits=${waits || undefined} aria-hidden="true">
      ${BLADES.map((number) => html`<div class="blade" key=${number} style=${{ '--number': number }} />`)}
      <div class="finger" />
      <div class="palm" />
    </div>
  `;
}
