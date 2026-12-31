// What any part of the page may ask for: a message, a question before something is deleted, and a snap of the claw.

import { createContext, html, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from './library/htm-preact.js';
import { Icon } from './icon.js';

const SHOWN_FOR = 5_000;
const Shell = createContext(null);

export const useShell = () => useContext(Shell);

// A window over the page. A click beside it or Escape closes it, unless it has something that would be lost.
export function Window({ className, isKept, onClose, children }) {
  const dialog = useRef(null);
  useLayoutEffect(() => dialog.current.showModal(), []);
  return html`
    <dialog
      class=${className}
      ref=${dialog}
      onCancel=${(event) => isKept && event.preventDefault()}
      onClick=${({ target }) => target === dialog.current && !isKept && dialog.current.close()}
      onClose=${() => onClose(dialog.current.returnValue)}
    >
      ${children}
    </dialog>
  `;
}

function Question({ question, onAnswer }) {
  return html`
    <${Window} className="question" onClose=${(answer) => onAnswer(answer === 'yes')}>
      <form method="dialog">
        <h2>${question.title}</h2>
        <p>${question.text}</p>
        <footer>
          <button class="button" value="no">Cancel</button>
          <button class="button is-danger" value="yes" autofocus>${question.action}</button>
        </footer>
      </form>
    <//>
  `;
}

// The app puts the names of columns in backticks.
export function Told({ text }) {
  return text.split('`').map((part, at) => (at % 2 === 1 ? html`<b>${part}</b>` : part));
}

function Message({ message, onEnd }) {
  useEffect(() => {
    const timer = setTimeout(onEnd, SHOWN_FOR);
    return () => clearTimeout(timer);
  }, []);
  return html`
    <div class="message" role=${message.isError ? 'alert' : 'status'} data-error=${message.isError || undefined}>
      <${Icon} name=${message.isError ? 'close' : 'check'} size="16" />
      <span><${Told} text=${message.text} /></span>
      <button aria-label="Close" onClick=${onEnd}><${Icon} name="close" size="14" /></button>
    </div>
  `;
}

export function ShellProvider({ onSnap, children }) {
  const [messages, setMessages] = useState([]);
  const [question, setQuestion] = useState(null);
  const last = useRef(0);

  const shell = useMemo(() => {
    const show = (text, isError) => {
      last.current += 1;
      setMessages((before) => [...before.slice(-2), { number: last.current, text, isError }]);
    };
    const fail = (error) => show(error.message, true);
    return {
      tell: (text) => show(text, false),
      fail,
      // For what the page asks by itself: the header says already that the app is gone.
      failUnlessGone: (error) => !error.isGone && fail(error),
      confirm: (asked) => new Promise((answered) => setQuestion({ ...asked, answered })),
      snap: onSnap,
    };
  }, []);

  const end = (number) => setMessages((before) => before.filter((message) => message.number !== number));
  function answer(isYes) {
    question.answered(isYes);
    setQuestion(null);
  }
  return html`
    <${Shell.Provider} value=${shell}>
      ${children}
      ${question && html`<${Question} question=${question} onAnswer=${answer} />`}
      <div class="messages">
        ${messages.map(
          (message) => html`<${Message} key=${message.number} message=${message} onEnd=${() => end(message.number)} />`,
        )}
      </div>
    <//>
  `;
}
