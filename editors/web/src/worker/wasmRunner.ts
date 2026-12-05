/**
 * Pure WebAssembly C-ABI bridge for `villanelle_v2_wasm.wasm`.
 * Works identically inside a browser Web Worker and in Node.js tests.
 * Automatically recovers from `OUT_OF_TIME` ([J6]) traps by re-instantiating
 * the compiled `WebAssembly.Module` in <1ms.
 */

interface WasmExports {
  memory: WebAssembly.Memory;
  vn2_alloc: (len: number) => number;
  vn2_dealloc: (ptr: number, len: number) => void;
  vn2_call: (ptr: number, len: number) => bigint;
  vn2_last_panic_ptr: () => number;
  vn2_last_panic_len: () => number;
}

export interface WasmBridge {
  call<T = unknown>(request: Record<string, unknown>): T;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8');

export async function createWasmBridge(source: BufferSource | WebAssembly.Module): Promise<WasmBridge> {
  const compiledModule =
    source instanceof WebAssembly.Module ? source : await WebAssembly.compile(source);

  const instantiate = (): WasmExports => {
    const instance = new WebAssembly.Instance(compiledModule, {});
    return instance.exports as unknown as WasmExports;
  };

  let exports = instantiate();

  function readPanicMessage(): string {
    try {
      const ptr = exports.vn2_last_panic_ptr() >>> 0;
      const len = exports.vn2_last_panic_len() >>> 0;
      if (ptr && len > 0) {
        const bytes = new Uint8Array(exports.memory.buffer, ptr, len);
        return decoder.decode(bytes);
      }
    } catch {
      // Ignore secondary read failure
    }
    return '';
  }

  return {
    call<T = unknown>(request: Record<string, unknown>): T {
      const jsonReq = JSON.stringify(request);
      const reqBytes = encoder.encode(jsonReq);
      const reqPtr = exports.vn2_alloc(reqBytes.length) >>> 0;
      new Uint8Array(exports.memory.buffer, reqPtr, reqBytes.length).set(reqBytes);

      let packed: bigint;
      try {
        packed = exports.vn2_call(reqPtr, reqBytes.length);
      } catch (err) {
        const panicMsg = readPanicMessage();
        // Reset linear memory immediately so subsequent requests start clean
        exports = instantiate();
        if (panicMsg.includes('OUT_OF_TIME')) {
          return {
            ok: false,
            stage: 'check',
            timedOut: true,
            errors: [
              {
                file: null,
                control: null,
                line: 1,
                clause: 'J6',
                message: 'checker search exceeded the interactive step budget [J6]',
                counterexample: null,
              },
            ],
            warnings: [],
            proved: [],
            certificateCount: 0,
            certificateText: null,
            validatedCount: null,
            counts: null,
          } as unknown as T;
        }
        throw new Error(panicMsg || (err instanceof Error ? err.message : String(err)));
      }

      exports.vn2_dealloc(reqPtr, reqBytes.length);

      const outPtr = Number((packed >> 32n) & 0xffffffffn) >>> 0;
      const outLen = Number(packed & 0xffffffffn) >>> 0;
      const outBytes = new Uint8Array(exports.memory.buffer, outPtr, outLen);
      const jsonResp = decoder.decode(outBytes);
      exports.vn2_dealloc(outPtr, outLen);

      return JSON.parse(jsonResp) as T;
    },
  };
}
