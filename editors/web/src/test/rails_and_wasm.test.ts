import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  applySmartEditToText,
  computeEnterAction,
  computeOpenBracketMorph,
  computeOutdentRail,
  computePlainBackspace,
  formatPastedTextForRail,
} from '../rails/smartRails.ts';
import { matchAutoTransliteration } from '../rails/transliterate.ts';
import { decodeWorkspaceHash, encodeWorkspaceHash } from '../ui/share.ts';
import {
  DEFAULT_HALCYON_THEME_ID,
  HALCYON_THEMES,
  buildHalcyonMonacoTheme,
  deriveHalcyonTokens,
  resolveHalcyonTheme,
} from '../ui/halcyonThemes.ts';
import { createWasmBridge } from '../worker/wasmRunner.ts';
import type {
  AnalyzeResponse,
  CheckResponse,
  ControlInfo,
  EmitResponse,
  RunDirectivesResponse,
  StepInteractiveResponse,
} from '../worker/types.ts';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const WASM_PATH = path.resolve(__dirname, '../../public/villanelle_v2_wasm.wasm');

describe('Smart Rails structural editing engine', () => {
  it('opens body rail and inserts closing ╵ on Enter after control header', () => {
    const src = 'control spend(total: u32, used: u32) ■ left {value: u32} │ over';
    const plan = computeEnterAction(src.split('\n'), 1, src.length + 1);
    assert.ok(plan);
    const out = applySmartEditToText(src, plan);
    assert.equal(out.text, `${src}\n│ \n╵`);
    assert.equal(out.cursorLine, 2);
    assert.equal(out.cursorCol, 3);
  });

  it('draws the rail of a policy when Enter is pressed after its name', () => {
    for (const src of ['policy quiet', 'pub policy quiet(c: link)']) {
      const plan = computeEnterAction([src], 1, src.length + 1);
      assert.ok(plan);
      assert.equal(applySmartEditToText(src, plan).text, `${src}\n│ \n╵`);
    }
  });

  it('preserves rail continuity on repeated Enter and steps out explicitly via Shift+Tab / Shift+Backspace', () => {
    const s1 = 'control f(n: u32) ■ ok\n│ ↻ step(i: u32 := 0)\n╵';
    const p1 = computeEnterAction(s1.split('\n'), 2, s1.split('\n')[1].length + 1);
    assert.ok(p1);
    const afterLoop = applySmartEditToText(s1, p1);
    assert.equal(afterLoop.text, 'control f(n: u32) ■ ok\n│ ↻ step(i: u32 := 0)\n│ ║ \n╵');

    // Type `? i = n →` on line 3 and press Enter -> `│ ║ ┆ `
    const s2 = 'control f(n: u32) ■ ok\n│ ↻ step(i: u32 := 0)\n│ ║ ? i = n →\n╵';
    const p2 = computeEnterAction(s2.split('\n'), 3, s2.split('\n')[2].length + 1);
    assert.ok(p2);
    const afterTest = applySmartEditToText(s2, p2);
    assert.equal(
      afterTest.text,
      'control f(n: u32) ■ ok\n│ ↻ step(i: u32 := 0)\n│ ║ ? i = n →\n│ ║ ┆ \n╵',
    );

    // Pressing Enter a second time on empty `│ ║ ┆ ` preserves continuity (clean blank [Y9] line + continues `│ ║ ┆ `)
    const p3 = computeEnterAction(afterTest.text.split('\n'), 4, afterTest.cursorCol);
    assert.ok(p3);
    const blankContinued = applySmartEditToText(afterTest.text, p3);
    assert.equal(
      blankContinued.text,
      'control f(n: u32) ■ ok\n│ ↻ step(i: u32 := 0)\n│ ║ ? i = n →\n│ ║ ┆\n│ ║ ┆ \n╵',
    );

    // Plain Backspace on that empty line deletes the blank line without changing rail depth
    const pBack = computePlainBackspace(blankContinued.text.split('\n'), 5, blankContinued.cursorCol);
    assert.ok(pBack);
    const backJoined = applySmartEditToText(blankContinued.text, pBack);
    assert.equal(
      backJoined.text,
      'control f(n: u32) ■ ok\n│ ↻ step(i: u32 := 0)\n│ ║ ? i = n →\n│ ║ ┆\n╵',
    );

    // Explicit Shift+Tab / Shift+Backspace outdents `│ ║ ┆ ` -> `│ ║ ` -> `│ `
    const pOut1 = computeOutdentRail(afterTest.text.split('\n'), 4, afterTest.cursorCol);
    assert.ok(pOut1);
    const out1 = applySmartEditToText(afterTest.text, pOut1);
    assert.equal(
      out1.text,
      'control f(n: u32) ■ ok\n│ ↻ step(i: u32 := 0)\n│ ║ ? i = n →\n│ ║ \n╵',
    );

    const pOut2 = computeOutdentRail(out1.text.split('\n'), 4, out1.cursorCol);
    assert.ok(pOut2);
    const out2 = applySmartEditToText(out1.text, pOut2);
    assert.equal(
      out2.text,
      'control f(n: u32) ■ ok\n│ ↻ step(i: u32 := 0)\n│ ║ ? i = n →\n│ \n╵',
    );

    // Outdent on unclosed outermost empty `│ ` terminates the body with `╵`
    const unclosed = 'control g() ■ ok\n│ x := 1\n│ ';
    const pClose = computeOutdentRail(unclosed.split('\n'), 3, 3);
    assert.ok(pClose);
    assert.equal(applySmartEditToText(unclosed, pClose).text, 'control g() ■ ok\n│ x := 1\n╵');
  });

  it('distinguishes block path label `╞═ data` from inline `╞═ data: ■ ok` ([Y5])', () => {
    const blockLabel = 'control f() ■ ok\n╞═ data\n╵';
    const pBlock = computeEnterAction(blockLabel.split('\n'), 2, '╞═ data'.length + 1);
    assert.ok(pBlock);
    assert.equal(
      applySmartEditToText(blockLabel, pBlock).text,
      'control f() ■ ok\n╞═ data\n│ ┆ \n╵',
    );

    const inlineLabel = 'control f() ■ ok\n╞═ data: ■ ok\n╵';
    const pInline = computeEnterAction(inlineLabel.split('\n'), 2, '╞═ data: ■ ok'.length + 1);
    assert.ok(pInline);
    assert.equal(
      applySmartEditToText(inlineLabel, pInline).text,
      'control f() ■ ok\n╞═ data: ■ ok\n│ \n╵',
    );
  });

  it('auto-expands known contract arms on Enter after vertical Δ, with undoStopBefore fallback', () => {
    const controls: ControlInfo[] = [
      {
        name: 'open',
        coreName: 'open',
        public: false,
        isAsync: false,
        isExtern: true,
        isPure: false,
        faults: false,
        parameters: [{ name: 'path', ty: '&string', passMode: 'shared', defaultValue: '""' }],
        contract: [
          { name: 'opened', fields: [{ name: 'file', ty: 'handle' }] },
          { name: 'not_found', fields: [] },
          { name: 'denied', fields: [] },
        ],
        uses: ['io'],
      },
    ];
    const src = 'control show(p: &string) ■ missing │ failed\n│ Δ open(p)\n╵';
    const plan = computeEnterAction(src.split('\n'), 2, '│ Δ open(p)'.length + 1, controls);
    assert.ok(plan);
    assert.ok(plan.undoStopBefore, 'must include single-arm fallback for single Undo');

    const fallbackOnly = applySmartEditToText(src, plan.undoStopBefore!);
    assert.equal(fallbackOnly.text, 'control show(p: &string) ■ missing │ failed\n│ Δ open(p)\n│ └ \n╵');

    const expanded = applySmartEditToText(src, plan);
    assert.ok(expanded.text.includes('│ ├ opened {file}'));
    assert.ok(expanded.text.includes('│ ├ not_found     → '));
    assert.ok(expanded.text.includes('│ └ denied        → '));
  });

  it('promotes └ to ├ when adding another arm, and morphs [ on empty rails', () => {
    const src = '│ Δ check()\n│ └ first → ok';
    const p = computeEnterAction(src.split('\n'), 2, '│ └ first → ok'.length + 1);
    assert.ok(p);
    const out = applySmartEditToText(src, p);
    assert.equal(out.text, '│ Δ check()\n│ ├ first → ok\n│ └ ');

    // Morph `[` on `│ ` and `│ ║ `
    const m1 = computeOpenBracketMorph('│ ', 1, 3);
    assert.ok(m1);
    assert.equal(applySmartEditToText('│ ', m1).text, '╞═ ');

    const m2 = computeOpenBracketMorph('│ ║ ', 1, 5);
    assert.ok(m2);
    assert.equal(applySmartEditToText('│ ║ ', m2).text, '│ ╠═ ');

    // Explicit outdent on `│ ║ ┆ x` removes `┆ ` while keeping `x`
    const outdent = computeOutdentRail(['│ ║ ┆ x'], 1, 7);
    assert.ok(outdent);
    assert.equal(applySmartEditToText('│ ║ ┆ x', outdent).text, '│ ║ x');

    // Outdent on empty `│ └ ` after `│ ├ a` restores `├` back to `└`
    const armOut = computeOutdentRail(['│ Δ f()', '│ ├ a', '│ └ '], 3, 5);
    assert.ok(armOut);
    assert.equal(applySmartEditToText('│ Δ f()\n│ ├ a\n│ └ ', armOut).text, '│ Δ f()\n│ └ a\n│ ');

    // Paste plain lines inside `│ ║ ` prefixes lines 2..N
    const pasted = formatPastedTextForRail('│ ║ ', 5, 'a := 1\nb := 2');
    assert.equal(pasted, 'a := 1\n│ ║ b := 2');

    // [Y7] Marked arm ending with `{` continues 4 spaces in from arm head (`parentSpine + 6 spaces`)
    const wideArm = '│ ├ low {value} → ■ done {';
    const pWide = computeEnterAction([wideArm], 1, wideArm.length + 1);
    assert.ok(pWide);
    assert.equal(applySmartEditToText(wideArm, pWide).text, '│ ├ low {value} → ■ done {\n│       ');

    // Open generic head `control swap<` does not prematurely open a `│ ` body rail
    assert.equal(computeEnterAction(['control swap<'], 1, 'control swap<'.length + 1), null);
  });
});

describe('Halcyon Carbon Optics default theme & derived opaques', () => {
  it('defaults to Carbon Optics and reproduces libhalcyon integer blend opaques', () => {
    assert.equal(DEFAULT_HALCYON_THEME_ID, 'carbon');
    const carbon = resolveHalcyonTheme(undefined);
    assert.equal(carbon.id, 'carbon');
    assert.equal(carbon.desktop, '#050607');
    assert.equal(carbon.open, '#121516');
    assert.equal(carbon.amber, '#C7B98B');

    // Pinned against `carbon_derives_the_kits_opaques` in `libhalcyon::instrument`:
    const derived = deriveHalcyonTokens(carbon);
    assert.equal(derived.openHeader, '#151819');

    // Legacy `'dark'` / `'light'` preference keys map cleanly to Halcyon themes
    assert.equal(resolveHalcyonTheme('dark').id, 'carbon');
    assert.equal(resolveHalcyonTheme('light').light, true);

    assert.equal(HALCYON_THEMES.length, 15);
    for (const theme of HALCYON_THEMES) {
      const monacoTheme = buildHalcyonMonacoTheme(theme);
      assert.equal(monacoTheme.colors['editor.background'], theme.open);
      assert.equal(monacoTheme.colors['editorCursor.foreground'], theme.amber);
      assert.ok(monacoTheme.rules.length >= 20);
    }
  });
});

describe('Context-aware [G8] glyph transliteration', () => {
  it('converts [G8] words, operators, comments, and backslash shortcuts in valid code contexts', () => {
    assert.equal(matchAutoTransliteration('│ delta ', 9)?.replacement, 'Δ ');
    assert.equal(matchAutoTransliteration('│ exit ', 8)?.replacement, '■ ');
    assert.equal(matchAutoTransliteration('│ close(move ', 14)?.replacement, '▾');
    assert.equal(matchAutoTransliteration('    where ', 11)?.replacement, '⊢ ');
    assert.equal(matchAutoTransliteration('│ ? a !=', 9)?.replacement, '≠');
    assert.equal(matchAutoTransliteration('│ ? a <=', 9)?.replacement, '≤');
    assert.equal(matchAutoTransliteration('│ ? a &&', 9)?.replacement, '∧');
    assert.equal(matchAutoTransliteration('│ ? a =>', 9)?.replacement, '→');
    assert.equal(matchAutoTransliteration('{ "a" |->', 10)?.replacement, '↦');
    assert.equal(matchAutoTransliteration('│ // ', 6)?.replacement, '┄ ');
    assert.equal(matchAutoTransliteration('│ \\fa ', 7)?.replacement, '∀');
  });

  it('refuses to transliterate inside strings, comments, //! directives, member access, or decl names', () => {
    assert.equal(matchAutoTransliteration('│ msg := "delta ', 17), null);
    assert.equal(matchAutoTransliteration('│ msg := "a =>', 15), null);
    assert.equal(matchAutoTransliteration('│ ┄ delta ', 11), null);
    assert.equal(
      matchAutoTransliteration('//! run f(1) with [open ->', 27),
      null,
      'must never touch //! directives',
    );
    assert.equal(matchAutoTransliteration('//!', 4), null);
    assert.equal(matchAutoTransliteration('control delta ', 15), null);
    assert.equal(matchAutoTransliteration('│ foo.exit ', 12), null);
    assert.equal(matchAutoTransliteration('│ my_delta ', 12), null);
  });
});

describe('URL hash workspace encoding & WASM end-to-end integration', () => {
  it('roundtrips multi-tab workspace through compressed #vn2= hash', async () => {
    const sample = {
      active: 'main.rails',
      tabs: [
        { name: 'main.rails', content: 'import "lib.rails" as lib\ncontrol main() ■ ok\n│ ■ ok\n╵\n' },
        { name: 'lib.rails', content: 'pub function id(x: u32): u32 := x\n' },
      ],
    };
    const hash = await encodeWorkspaceHash(sample);
    assert.ok(hash.startsWith('#vn2'));
    const decoded = await decodeWorkspaceHash(hash);
    assert.deepEqual(decoded, sample);
  });

  it('runs villanelle_v2_wasm.wasm end-to-end (multi-file VFS, check, emit, directives, stepper, [J6] recovery)', async () => {
    const wasmBytes = fs.readFileSync(WASM_PATH);
    const bridge = await createWasmBridge(wasmBytes);

    const files = {
      'ordering.txt': fs.readFileSync(
        path.resolve(__dirname, '../../../../docs/v2/corpus/library/ordering.txt'),
        'utf8',
      ),
      'ordered_search.txt': fs.readFileSync(
        path.resolve(__dirname, '../../../../docs/v2/corpus/library/ordered_search.txt'),
        'utf8',
      ),
    };

    // 1. Multi-file analyze, format_with_files, & Phase 3 proof check with certificate validation
    const analyzed = bridge.call<AnalyzeResponse>({
      op: 'analyze',
      entryFile: 'ordered_search.txt',
      files,
    });
    assert.equal(analyzed.ok, true);
    assert.ok((analyzed.controls?.length ?? 0) >= 3);

    const formattedMulti = bridge.call<{ ok: boolean; formatted?: string }>({
      op: 'format',
      entryFile: 'ordered_search.txt',
      files,
    });
    assert.equal(formattedMulti.ok, true);
    assert.ok(formattedMulti.formatted?.includes('import "ordering.txt" as ordering'));

    const checked = bridge.call<CheckResponse>({
      op: 'check',
      entryFile: 'ordered_search.txt',
      files,
      includeCertificates: true,
    });
    assert.equal(checked.ok, true, JSON.stringify(checked.errors));
    assert.ok((checked.validatedCount ?? 0) > 0);

    // 2. Emit Core / Expanded / LLVM IR / C ABI on concrete show_file.rails
    const showFileSrc = fs.readFileSync(
      path.resolve(__dirname, '../../../../v2/tests/slice1_surface/show_file.rails'),
      'utf8',
    );
    const emitted = bridge.call<EmitResponse>({
      op: 'emit',
      entryFile: 'show_file.rails',
      files: { 'show_file.rails': showFileSrc },
    });
    assert.equal(emitted.ok, true);
    assert.ok(emitted.llvmIr?.includes('define '));
    assert.ok(emitted.cHeader?.includes('vn2_'));

    // 3. Batch //! run directives
    const batch = bridge.call<RunDirectivesResponse>({
      op: 'run_directives',
      entryFile: 'show_file.rails',
      files: { 'show_file.rails': showFileSrc },
    });
    assert.equal(batch.ok, true);
    assert.equal(batch.totalRuns, 5);
    assert.equal(batch.passedRuns, 5);

    // 4. Interactive Host Stepper + rewind
    const paused = bridge.call<StepInteractiveResponse>({
      op: 'step_interactive',
      entryFile: 'show_file.rails',
      files: { 'show_file.rails': showFileSrc },
      entry: 'show_file',
      args: ['1'],
      steps: [{ kind: 'call', control: 'open', alternative: 'opened', payload: ['10'] }],
    });
    assert.equal(paused.status, 'paused');
    assert.equal(paused.prompt?.promptKind, 'call');
    if (paused.prompt?.promptKind === 'call') {
      assert.equal(paused.prompt.control, 'read');
    }

    // 5. Tick budget ([J6]) trap + automatic <1ms WASM instance recovery!
    // The budget is polled at each 4,096th count, and each question is a count.
    // So a program with more questions than that spends a budget of one,
    // however little work the search does for each.
    const manyQuestions = Array.from(
      { length: 1000 },
      (_, index) =>
        `control share_${index}(a: u32, b: u32) ■ result {value: u32}\n` +
        '│ ? b = 0 → ■ result {0}\n│ ■ result {a ÷ b}\n╵\n',
    ).join('\n');
    const unlimited = bridge.call<CheckResponse>({
      op: 'check',
      entryFile: 'many.rails',
      files: { 'many.rails': manyQuestions },
    });
    assert.equal(unlimited.ok, true, JSON.stringify(unlimited.errors));
    assert.ok((unlimited.counts?.queries ?? 0) > 4096, JSON.stringify(unlimited.counts));
    const timedOut = bridge.call<CheckResponse>({
      op: 'check',
      entryFile: 'many.rails',
      files: { 'many.rails': manyQuestions },
      tickLimit: 1,
    });
    assert.equal(timedOut.ok, false);
    assert.equal(timedOut.timedOut, true);
    assert.equal(timedOut.errors[0]?.clause, 'J6');

    // Verify the bridge recovered cleanly right after the WASM trap!
    const afterTrap = bridge.call<AnalyzeResponse>({
      op: 'analyze',
      entryFile: 'show_file.rails',
      files: { 'show_file.rails': showFileSrc },
    });
    assert.equal(afterTrap.ok, true);

    // Verify RC45 WASM tick-budget repeatability across consecutive checks on the same instance
    const rc45First = bridge.call<CheckResponse>({
      op: 'check',
      entryFile: 'show_file.rails',
      files: { 'show_file.rails': showFileSrc },
      tickLimit: 2,
    });
    const rc45Second = bridge.call<CheckResponse>({
      op: 'check',
      entryFile: 'show_file.rails',
      files: { 'show_file.rails': showFileSrc },
      tickLimit: 2,
    });
    assert.equal(rc45First.ok, true);
    assert.equal(rc45Second.ok, true);
    assert.deepEqual(rc45First.counts, rc45Second.counts);

    // 6. Generic declaration continued opening angle `<` fixture (`8f1bd20`)
    const pairsBase = fs.readFileSync(
      path.resolve(__dirname, '../../../../v2/tests/generics/pairs.rails'),
      'utf8',
    );
    const pairsContinued = pairsBase.replace(
      'struct pair<item> {left: item, right: item}',
      'struct pair<\n    item> {left: item, right: item}',
    );
    const fmtPairs = bridge.call<{ ok: boolean; formatted?: string }>({
      op: 'format',
      entryFile: 'pairs.rails',
      files: { 'pairs.rails': pairsContinued },
    });
    assert.equal(fmtPairs.ok, true);
    assert.ok(
      fmtPairs.formatted?.includes('struct pair<\n    item> {left: item, right: item}'),
      'WASM formatter must preserve continued opening angle in generic head',
    );
    const runPairs = bridge.call<RunDirectivesResponse>({
      op: 'run_directives',
      entryFile: 'pairs.rails',
      files: { 'pairs.rails': fmtPairs.formatted! },
    });
    assert.equal(runPairs.ok, true);
    assert.equal(runPairs.totalRuns, 4);
    assert.equal(runPairs.passedRuns, 4);
  });
});
