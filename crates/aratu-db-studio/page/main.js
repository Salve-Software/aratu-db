import { html, render } from './library/htm-preact.js';
import { Studio } from './studio.js';

render(html`<${Studio} />`, document.body);
