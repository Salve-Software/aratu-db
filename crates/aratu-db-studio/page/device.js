// The app that is looked at.

import { useEffect, useMemo, useRef, useState } from './library/htm-preact.js';
import { Connection } from './connection.js';

const A_RELOAD = 4_000;
const PLATFORMS = { ios: 'iOS', android: 'Android', macos: 'macOS', linux: 'Linux', windows: 'Windows' };

export const platformOf = ({ platform }) => PLATFORMS[platform] ?? platform;

export const isPhone = ({ platform }) => platform === 'ios' || platform === 'android';

// An app that was reloaded has another id.
export function foundIn(devices, wanted) {
  const isSame = ({ dbName, platform }) => dbName === wanted.dbName && platform === wanted.platform;
  return devices.find(({ id }) => id === wanted.id) ?? devices.find(isSame) ?? null;
}

function appOf(connection, id, listeners) {
  const ask = (type, asked, patience) => connection.ask(id, type, asked, patience);
  return {
    ask,
    query: (sql, params = [], patience) => ask('execute', { sql, params }, patience),
    onChange(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

export function useDevice() {
  const [{ isRunning, devices, address }, setState] = useState({ isRunning: true, devices: [], address: null });
  const [wanted, choose] = useState(null);
  const listeners = useMemo(() => new Set(), []);
  const connection = useRef(null);
  const shown = useRef(null);

  const found = wanted && foundIn(devices, wanted);
  const device = found ?? wanted;
  const isConnected = found !== null;
  shown.current = device?.id;

  useEffect(() => {
    connection.current = new Connection({
      onDevices: ({ devices, address }) => setState({ isRunning: true, devices, address }),
      onChange({ deviceId, tables }) {
        if (deviceId === shown.current) for (const listener of [...listeners]) listener(tables);
      },
      onClose: () => setState((before) => ({ ...before, isRunning: false, devices: [] })),
    });
  }, []);

  // Another app takes the place of one that is gone, but not of one that is only reloaded.
  useEffect(() => {
    if (isConnected) return;
    const chooseNext = () => choose(devices[0] ?? null);
    if (!wanted) {
      chooseNext();
      return;
    }
    const timer = setTimeout(chooseNext, A_RELOAD);
    return () => clearTimeout(timer);
  }, [isConnected, devices]);

  const app = useMemo(() => device && appOf(connection.current, device.id, listeners), [device?.id]);
  return { isRunning, devices, address, device, isConnected, app, choose };
}
