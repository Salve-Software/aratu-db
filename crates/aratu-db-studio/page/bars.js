// What floats over the rows while something is not finished: values that are not saved, and rows that are selected.

import { html, useEffect } from './library/htm-preact.js';

function Bar({ text, cancel, onCancel, action, onAction }) {
  return html`
    <div class="bar" role="status">
      <span>${text}</span>
      <button class="bar-button" onClick=${onCancel}>${cancel}</button>
      <button class="bar-button is-main" onClick=${onAction}>${action}</button>
    </div>
  `;
}

export function Unsaved({ count, onDiscard, onSave }) {
  useEffect(() => {
    function onKeyDown(event) {
      if (event.key !== 's' || !(event.metaKey || event.ctrlKey)) return;
      event.preventDefault();
      onSave();
    }
    document.addEventListener('keydown', onKeyDown);
    return () => document.removeEventListener('keydown', onKeyDown);
  });
  const text = `${count} unsaved ${count === 1 ? 'change' : 'changes'}`;
  return html`<${Bar} text=${text} cancel="Discard" onCancel=${onDiscard} action="Save" onAction=${onSave} />`;
}

export function Selected({ text, onClear, onDelete }) {
  return html`<${Bar} text=${text} cancel="Clear" onCancel=${onClear} action="Delete" onAction=${onDelete} />`;
}
