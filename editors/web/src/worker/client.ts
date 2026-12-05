import type {
  AnalyzeResponse,
  CheckResponse,
  EmitResponse,
  ReplayStep,
  RunDirectivesResponse,
  StepInteractiveResponse,
} from './types';

interface PendingCall {
  resolve: (val: unknown) => void;
  reject: (err: Error) => void;
  isCheck: boolean;
}

/**
 * Cancellable Web Worker client for `villanelle_v2_wasm.wasm`.
 * Supports terminating and immediately respawning the worker if a long
 * solver check is superseded or cancelled by the user.
 */
export class Vn2Client {
  private worker!: Worker;
  private nextId = 1;
  private pending = new Map<number, PendingCall>();
  private readyPromise!: Promise<void>;
  private wasmUrl: string;
  public onStatusChange?: (status: 'loading' | 'ready' | 'checking' | 'error', detail?: string) => void;

  constructor(wasmUrl = `${import.meta.env.BASE_URL}villanelle_v2_wasm.wasm`) {
    this.wasmUrl = wasmUrl;
    this.spawnWorker();
  }

  private spawnWorker(): void {
    this.onStatusChange?.('loading', 'Loading compiler...');
    this.worker = new Worker(new URL('./vn2.worker.ts', import.meta.url), { type: 'module' });
    this.worker.onmessage = (e: MessageEvent) => {
      const { id, ok, result, error } = e.data;
      const entry = this.pending.get(id);
      if (!entry) return;
      this.pending.delete(id);
      if (ok) {
        entry.resolve(result);
      } else {
        entry.reject(new Error(error || 'WASM worker call failed'));
      }
    };
    this.worker.onerror = (err) => {
      for (const [, entry] of this.pending) {
        entry.reject(new Error(err.message || 'Web Worker crashed'));
      }
      this.pending.clear();
      this.onStatusChange?.('error', 'Worker error');
    };

    const initId = this.nextId++;
    this.readyPromise = new Promise<void>((resolve, reject) => {
      this.pending.set(initId, {
        resolve: () => {
          this.onStatusChange?.('ready', 'villanelle-v2 ready');
          resolve();
        },
        reject: (err) => {
          this.onStatusChange?.('error', err.message);
          reject(err);
        },
        isCheck: false,
      });
      this.worker.postMessage({ id: initId, type: 'init', wasmUrl: this.wasmUrl });
    });
  }

  public async whenReady(): Promise<void> {
    return this.readyPromise;
  }

  /**
   * Cancels any in-flight check by terminating and respawning the Worker.
   * Browser HTTP/memory cache makes WASM reload instantaneous.
   */
  public cancelInFlightChecks(): void {
    let hadCheck = false;
    for (const [, entry] of this.pending) {
      if (entry.isCheck) {
        hadCheck = true;
        entry.reject(new Error('CANCELLED'));
      }
    }
    if (!hadCheck) return;
    for (const [id, entry] of this.pending) {
      if (!entry.isCheck) {
        entry.reject(new Error('CANCELLED'));
      }
      this.pending.delete(id);
    }
    this.worker.terminate();
    this.spawnWorker();
  }

  private async rpc<T>(payload: Record<string, unknown>, isCheck = false): Promise<T> {
    await this.readyPromise;
    const id = this.nextId++;
    if (isCheck) {
      this.onStatusChange?.('checking', 'Proving...');
    }
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, {
        resolve: (val) => {
          if (isCheck) this.onStatusChange?.('ready', 'villanelle-v2 ready');
          resolve(val as T);
        },
        reject: (err) => {
          if (isCheck && err.message !== 'CANCELLED') {
            this.onStatusChange?.('ready', 'villanelle-v2 ready');
          }
          reject(err);
        },
        isCheck,
      });
      this.worker.postMessage({ id, type: 'call', wasmUrl: this.wasmUrl, payload });
    });
  }

  public format(
    entryFile: string,
    files: Record<string, string>,
  ): Promise<{ ok: boolean; formatted?: string; file?: string | null; line?: number; clause?: string; error?: string }> {
    return this.rpc({ op: 'format', entryFile, files });
  }

  public analyze(entryFile: string, files: Record<string, string>): Promise<AnalyzeResponse> {
    return this.rpc({ op: 'analyze', entryFile, files });
  }

  public check(
    entryFile: string,
    files: Record<string, string>,
    options: { includeCertificates?: boolean; tickLimit?: number } = {},
  ): Promise<CheckResponse> {
    return this.rpc(
      {
        op: 'check',
        entryFile,
        files,
        includeCertificates: options.includeCertificates ?? true,
        tickLimit: options.tickLimit ?? 600,
      },
      true,
    );
  }

  public validateCertificates(text: string): Promise<{ ok: boolean; validatedCount?: number; error?: string }> {
    return this.rpc({ op: 'validate_certificates', text });
  }

  public emit(entryFile: string, files: Record<string, string>, usizeBits: 32 | 64 = 64): Promise<EmitResponse> {
    return this.rpc({ op: 'emit', entryFile, files, usizeBits });
  }

  public runDirectives(entryFile: string, files: Record<string, string>): Promise<RunDirectivesResponse> {
    return this.rpc({ op: 'run_directives', entryFile, files });
  }

  public stepInteractive(params: {
    entryFile: string;
    files: Record<string, string>;
    entry: string;
    args: string[];
    steps: ReplayStep[];
    fuel?: number;
  }): Promise<StepInteractiveResponse> {
    return this.rpc({ op: 'step_interactive', ...params });
  }
}
