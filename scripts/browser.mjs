// Chrome without a window, as far as a test needs it. It speaks the protocol of its developer tools.

import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const PLACES = ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/usr/bin/google-chrome', '/usr/bin/chromium'];
const PATIENCE = 10_000;
const PAUSE = 50;
const KEYS = { Enter: 13, Escape: 27, Tab: 9, ArrowDown: 40 };

const pause = () => new Promise((over) => setTimeout(over, PAUSE));

export class Browser {
  #waiting = new Map();
  #number = 0;
  errors = [];

  static async open(address, { width = 1280, height = 800 } = {}) {
    const program = process.env.CHROME ?? PLACES.find(existsSync);
    if (!program) throw new Error('there is no Chrome. `CHROME` can say where it is');
    const browser = new Browser();
    browser.folder = mkdtempSync(join(tmpdir(), 'aratu-db-browser-'));
    const options = ['--headless', '--no-first-run', '--hide-scrollbars', '--remote-debugging-port=0'];
    browser.program = spawn(program, [...options, `--user-data-dir=${browser.folder}`]);
    try {
      await browser.#connect();
      const { targetId } = await browser.#ask('Target.createTarget', { url: 'about:blank' });
      browser.session = (await browser.#ask('Target.attachToTarget', { targetId, flatten: true })).sessionId;
      await browser.#ask('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
      await browser.#ask('Runtime.enable');
      await browser.#ask('Page.navigate', { url: address });
      return browser;
    } catch (error) {
      await browser.close();
      throw error;
    }
  }

  async #connect() {
    const address = await new Promise((found, failed) => {
      let said = '';
      this.program.stderr.on('data', (text) => {
        said += text;
        const told = /listening on (ws:\S+)/.exec(said);
        if (told) found(told[1]);
      });
      this.program.on('exit', () => failed(new Error(said)));
    });
    this.socket = new WebSocket(address);
    this.socket.onmessage = ({ data }) => this.#hear(JSON.parse(data));
    await new Promise((open) => (this.socket.onopen = open));
  }

  #hear({ id, method, params, result, error }) {
    if (method === 'Runtime.exceptionThrown') this.errors.push(params.exceptionDetails.exception?.description);
    if (method === 'Runtime.consoleAPICalled' && params.type === 'error') this.errors.push(params.args[0]?.value);
    const waiting = this.#waiting.get(id);
    if (error) waiting?.failed(new Error(error.message));
    else waiting?.answered(result);
  }

  #ask(method, params = {}) {
    this.#number += 1;
    const id = this.#number;
    this.socket.send(JSON.stringify({ id, method, params, sessionId: this.session }));
    return new Promise((answered, failed) => this.#waiting.set(id, { answered, failed }));
  }

  // Runs a function in the page, which gets the other values.
  async run(what, ...values) {
    const expression = `(${what})(...${JSON.stringify(values)})`;
    const about = { expression, returnByValue: true, awaitPromise: true };
    const { result, exceptionDetails } = await this.#ask('Runtime.evaluate', about);
    if (exceptionDetails) throw new Error(exceptionDetails.exception.description);
    return result.value;
  }

  async until(what, isWanted, message) {
    const end = Date.now() + PATIENCE;
    let last;
    while (Date.now() < end) {
      last = await this.run(what);
      if (isWanted(last)) return last;
      await pause();
    }
    throw new Error(`${message}: ${JSON.stringify(last)}\n${this.errors.join('\n')}`);
  }

  // Clicks what has this selector and this text, with the mouse. Like a user it waits until that is still and nothing is over it.
  async click(selector, text = '', times = 1) {
    const find = `() => {
      const found = [...document.querySelectorAll(${JSON.stringify(selector)})];
      const named = (element) => element.textContent + (element.getAttribute('aria-label') ?? '');
      const element = found.find((element) => named(element).includes(${JSON.stringify(text)}));
      element?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      const box = element?.getBoundingClientRect();
      const place = box && [box.x + box.width / 2, box.y + box.height / 2];
      return place && element.contains(document.elementFromPoint(...place)) ? place : null;
    }`;
    let last;
    const isStill = (place) => {
      const before = last;
      last = String(place);
      return place && last === before;
    };
    const [x, y] = await this.until(find, isStill, `there is no ${selector} with "${text}"`);
    for (let clickCount = 1; clickCount <= times; clickCount += 1) {
      for (const type of ['mousePressed', 'mouseReleased']) {
        await this.#ask('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount });
      }
    }
  }

  type(text) {
    return this.#ask('Input.insertText', { text });
  }

  async press(key) {
    const text = key === 'Enter' ? '\r' : undefined;
    const about = { key, code: key, windowsVirtualKeyCode: KEYS[key] };
    await this.#ask('Input.dispatchKeyEvent', { type: 'keyDown', text, ...about });
    await this.#ask('Input.dispatchKeyEvent', { type: 'keyUp', ...about });
  }

  // Its other processes write into the folder for a moment longer.
  async close() {
    const ended = this.program.exitCode === null && once(this.program, 'exit');
    if (this.socket) this.#ask('Browser.close').catch(() => {});
    else this.program.kill();
    await ended;
    rmSync(this.folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
}
