/// <reference lib="webworker" />
import { createWasmBridge, type WasmBridge } from './wasmRunner';

let bridgePromise: Promise<WasmBridge> | null = null;

async function ensureBridge(wasmUrl: string): Promise<WasmBridge> {
  if (!bridgePromise) {
    bridgePromise = (async () => {
      const resp = await fetch(wasmUrl);
      if (!resp.ok) {
        throw new Error(`Failed to fetch WASM (${resp.status} ${resp.statusText})`);
      }
      const bytes = await resp.arrayBuffer();
      return createWasmBridge(bytes);
    })();
  }
  return bridgePromise;
}

self.onmessage = async (event: MessageEvent) => {
  const msg = event.data as {
    id: number;
    type: 'init' | 'call';
    wasmUrl?: string;
    payload?: Record<string, unknown>;
  };

  try {
    if (msg.type === 'init') {
      await ensureBridge(msg.wasmUrl || './villanelle_v2_wasm.wasm');
      self.postMessage({ id: msg.id, ok: true, ready: true });
      return;
    }
    const bridge = await ensureBridge(msg.wasmUrl || './villanelle_v2_wasm.wasm');
    const result = bridge.call(msg.payload || {});
    self.postMessage({ id: msg.id, ok: true, result });
  } catch (err) {
    self.postMessage({
      id: msg.id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  }
};
