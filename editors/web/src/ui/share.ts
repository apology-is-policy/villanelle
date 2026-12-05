/**
 * URL hash workspace serializer (`#v1=...`) using browser/Node native
 * CompressionStream / DecompressionStream (`deflate-raw` + base64url)
 * so multi-tab workspaces share cleanly on GitHub Pages with zero backend.
 */

export interface SharedWorkspacePayload {
  active: string;
  tabs: Array<{ name: string; content: string }>;
}

function toBase64Url(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function fromBase64Url(b64url: string): Uint8Array {
  const padded = b64url.replace(/-/g, '+').replace(/_/g, '/');
  const padLen = (4 - (padded.length % 4)) % 4;
  const binary = atob(padded + '='.repeat(padLen));
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

async function collectStream(stream: ReadableStream<Uint8Array>): Promise<Uint8Array> {
  const reader = stream.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    if (value) {
      chunks.push(value);
      total += value.length;
    }
  }
  const merged = new Uint8Array(total);
  let offset = 0;
  for (const c of chunks) {
    merged.set(c, offset);
    offset += c.length;
  }
  return merged;
}

export async function encodeWorkspaceHash(payload: SharedWorkspacePayload): Promise<string> {
  const jsonBytes = new TextEncoder().encode(JSON.stringify(payload));
  if (typeof CompressionStream === 'function') {
    const cs = new CompressionStream('deflate-raw');
    const writer = cs.writable.getWriter();
    void writer.write(jsonBytes);
    void writer.close();
    const compressed = await collectStream(cs.readable);
    return `#vn2=${toBase64Url(compressed)}`;
  }
  return `#vn2u=${toBase64Url(jsonBytes)}`;
}

export async function decodeWorkspaceHash(hash: string): Promise<SharedWorkspacePayload | null> {
  const clean = hash.startsWith('#') ? hash.slice(1) : hash;
  if (!clean) return null;
  try {
    if (clean.startsWith('vn2=')) {
      const compressed = fromBase64Url(clean.slice(4));
      if (typeof DecompressionStream !== 'function') return null;
      const ds = new DecompressionStream('deflate-raw');
      const writer = ds.writable.getWriter();
      void writer.write(compressed as Uint8Array<ArrayBuffer>);
      void writer.close();
      const raw = await collectStream(ds.readable);
      return JSON.parse(new TextDecoder().decode(raw)) as SharedWorkspacePayload;
    }
    if (clean.startsWith('vn2u=')) {
      const raw = fromBase64Url(clean.slice(5));
      return JSON.parse(new TextDecoder().decode(raw)) as SharedWorkspacePayload;
    }
  } catch {
    return null;
  }
  return null;
}
