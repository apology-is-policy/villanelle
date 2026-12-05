import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { createWasmBridge } from '../worker/wasmRunner.ts';
import type { AnalyzeResponse, CheckResponse } from '../worker/types.ts';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '../../../..');
const WASM_PATH = path.resolve(__dirname, '../../public/villanelle_v2_wasm.wasm');

describe('Full Examples Catalog & Corpus WASM Qualification', () => {
  it('checks every corpus and surface example referenced by catalog.ts inside villanelle_v2_wasm.wasm', async () => {
    const bridge = await createWasmBridge(fs.readFileSync(WASM_PATH));

    // 1. Verify welcome.rails show-off starter
    const catSource = fs.readFileSync(
      path.resolve(__dirname, '../examples/catalog.ts'),
      'utf8',
    );
    const welcomeMatch = /export const WELCOME_SHOWOFF_RAILS = `([\s\S]*?)`;/.exec(catSource);
    assert.ok(welcomeMatch, 'WELCOME_SHOWOFF_RAILS must exist in catalog.ts');
    const welcomeRails = welcomeMatch[1].replace(/\\`/g, '`');

    const welcomeCheck = bridge.call<CheckResponse>({
      op: 'check',
      entryFile: 'welcome.rails',
      source: welcomeRails,
      includeCertificates: true,
    });
    assert.equal(welcomeCheck.ok, true, JSON.stringify(welcomeCheck.errors));
    assert.ok((welcomeCheck.validatedCount ?? 0) >= 30);

    // 2. Verify multi-file 6-module settings HTTP service in WASM VFS!
    const settingsDir = path.join(REPO_ROOT, 'docs/v2/corpus/settings');
    const settingsFiles: Record<string, string> = {};
    for (const f of fs.readdirSync(settingsDir)) {
      if (f.endsWith('.txt')) {
        settingsFiles[f] = fs.readFileSync(path.join(settingsDir, f), 'utf8');
      }
    }
    const settingsAnalyze = bridge.call<AnalyzeResponse>({
      op: 'analyze',
      entryFile: 'server.txt',
      files: settingsFiles,
    });
    assert.equal(settingsAnalyze.ok, true, JSON.stringify(settingsAnalyze.errors));

    const settingsCheck = bridge.call<CheckResponse>({
      op: 'check',
      entryFile: 'server.txt',
      files: settingsFiles,
      includeCertificates: true,
    });
    assert.equal(settingsCheck.ok, true, JSON.stringify(settingsCheck.errors));
    assert.ok((settingsCheck.validatedCount ?? 0) > 0);

    // 3. Verify retry_client.txt, parser.txt, and multi-module interpreter.txt + parser.txt
    const retryText = fs.readFileSync(
      path.join(REPO_ROOT, 'docs/v2/corpus/programs/retry_client.txt'),
      'utf8',
    );
    const parserText = fs.readFileSync(
      path.join(REPO_ROOT, 'docs/v2/corpus/programs/parser.txt'),
      'utf8',
    );
    const interpText = fs.readFileSync(
      path.join(REPO_ROOT, 'docs/v2/corpus/programs/interpreter.txt'),
      'utf8',
    );

    assert.equal(
      bridge.call<CheckResponse>({
        op: 'check',
        entryFile: 'retry_client.txt',
        source: retryText,
      }).ok,
      true,
    );
    assert.equal(
      bridge.call<CheckResponse>({
        op: 'check',
        entryFile: 'parser.txt',
        source: parserText,
      }).ok,
      true,
    );
    assert.equal(
      bridge.call<CheckResponse>({
        op: 'check',
        entryFile: 'interpreter.txt',
        files: { 'interpreter.txt': interpText, 'parser.txt': parserText },
      }).ok,
      true,
    );
  });
});
