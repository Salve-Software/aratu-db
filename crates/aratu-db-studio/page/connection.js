// The socket to the program of the Studio, which passes each question on to an app.

const AGAIN = 1_000;
const PATIENCE = 10_000;
const STOPPED = 'the Studio does not run any more';

export class Connection {
  #listener;
  #socket;
  #waiting = new Map();
  #page = crypto.randomUUID();
  #number = 0;

  constructor(listener) {
    this.#listener = listener;
    this.#open();
  }

  #open() {
    this.#socket = new WebSocket(`ws://${location.host}`);
    this.#socket.onopen = () => this.#send({ role: 'browser' });
    this.#socket.onmessage = ({ data }) => this.#hear(JSON.parse(data));
    this.#socket.onclose = () => {
      for (const id of [...this.#waiting.keys()]) this.#answer({ id, error: STOPPED, isGone: true });
      this.#listener.onClose();
      setTimeout(() => this.#open(), AGAIN);
    };
  }

  #send(message) {
    this.#socket.send(JSON.stringify(message));
  }

  #hear(message) {
    if (message.type === 'devices') this.#listener.onDevices(message);
    else if (message.type === 'change') this.#listener.onChange(message);
    else this.#answer(message);
  }

  // `isGone` tells an error of the app from one that comes of its end.
  #answer({ id, ok, result, error, isGone }) {
    const asked = this.#waiting.get(id);
    if (!asked) return;
    this.#waiting.delete(id);
    clearTimeout(asked.timer);
    if (ok) asked.resolve(result);
    else asked.reject(Object.assign(new Error(error), { isGone }));
  }

  ask(deviceId, type, asked = {}, patience = PATIENCE) {
    this.#number += 1;
    const id = `${this.#page}-${this.#number}`;
    return new Promise((resolve, reject) => {
      if (this.#socket.readyState !== WebSocket.OPEN) {
        reject(Object.assign(new Error(STOPPED), { isGone: true }));
        return;
      }
      const error = 'the app does not answer. It may be in the background';
      const timer = setTimeout(() => this.#answer({ id, error }), patience);
      this.#waiting.set(id, { resolve, reject, timer });
      this.#send({ id, type, deviceId, ...asked });
    });
  }
}
