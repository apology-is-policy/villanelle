import * as monaco from 'monaco-editor/esm/vs/editor/editor.api';
import { BACKSLASH_GLYPH_MAP, WORD_GLYPH_MAP } from './transliterate';
import {
  HALCYON_THEMES,
  buildHalcyonMonacoTheme,
} from '../ui/halcyonThemes';
import type { ControlInfo } from '../worker/types';

export const LANGUAGE_ID = 'villanelle-rails';

const KEYWORDS = new Set([
  'control',
  'function',
  'outcome',
  'struct',
  'variant',
  'view',
  'copy',
  'trait',
  'implement',
  'for',
  'import',
  'as',
  'pub',
  'async',
  'extern',
  'resource',
  'policy',
  'require',
  'satisfies',
  'keeps',
  'contingency',
  'supervise',
  'recover',
  'escalate',
  'terminate',
  'fault',
  'faults',
  'uses',
  'emit',
  'spawn',
  'into',
  'await',
  'next',
  'cancel',
  'capture',
  'run',
  'forward',
  'auto',
  'clone',
  'old',
  'len',
  'on',
  'release',
  'if',
  'delta',
  'exit',
  'exits',
  'leave',
  'loop',
  'again',
  'where',
  'when',
  'impossible',
  'move',
]);

const BUILTIN_TYPES = new Set([
  'u8',
  'u16',
  'u32',
  'u64',
  'i8',
  'i16',
  'i32',
  'i64',
  'usize',
  'isize',
  'bool',
  'string',
  'bytes',
  'unit',
  'tasks',
  'option',
  'slice',
  'box',
]);

const RAIL_PREFIXES: ReadonlyArray<readonly [string, 'label' | 'arm' | 'stmt', string]> = [
  ['╞═', 'label', 'rail.junction'],
  ['╠═', 'label', 'rail.junction.loop'],
  ['├', 'arm', 'rail.branch'],
  ['└', 'arm', 'rail.branch'],
  ['║', 'stmt', 'rail.loop'],
  ['┆', 'stmt', 'rail.path'],
  ['│', 'stmt', 'rail'],
  ['╵', 'stmt', 'rail.end'],
];

const OPERATORS = new Set(['=', '≠', '≤', '≥', '<', '>', '∧', '∨', '¬', '÷', '+', '-', '*', '%']);

export interface TokenSpan {
  startIndex: number;
  scopes: string;
}

/**
 * Line-accurate Rails tokenizer adapted from `experiments/syntax_lab/play`,
 * enriched with distinct rail-role scopes (`rail`, `rail.loop`, `rail.junction`, `rail.path`)
 * and `//!` directive highlighting.
 */
export function tokenizeRailsLine(line: string): TokenSpan[] {
  const out: TokenSpan[] = [];
  const n = line.length;
  let i = 0;

  const put = (scopes: string, len: number) => {
    if (len <= 0) return;
    if (out.length > 0 && out[out.length - 1].scopes === scopes) {
      i += len;
      return;
    }
    out.push({ startIndex: i, scopes });
    i += len;
  };

  if (line.trimStart().startsWith('//!')) {
    put('directive', n);
    return out;
  }

  let kind: 'stmt' | 'label' | 'arm' = 'stmt';
  for (;;) {
    if (i < n && line[i] === ' ') {
      put('', 1);
      continue;
    }
    let matched: (typeof RAIL_PREFIXES)[number] | null = null;
    for (const entry of RAIL_PREFIXES) {
      if (line.startsWith(entry[0], i)) {
        matched = entry;
        break;
      }
    }
    if (!matched) break;
    kind = matched[1];
    put(matched[2], matched[0].length);
    if (matched[0] === '╞═' || matched[0] === '╠═' || matched[0] === '╵') {
      break;
    }
  }

  if (line.startsWith('┄', i) || line.startsWith('//', i)) {
    put('comment', n - i);
    return out;
  }

  let expectOut = kind === 'arm';
  let expectPath = false;
  let expectGroup = false;
  let expectCall = false;
  let depth = 0;
  let alt = false;

  if (kind === 'label') {
    while (i < n && line[i] !== ':') {
      if (line[i] === ' ') {
        put('', 1);
      } else {
        const m = /^[A-Za-z_][\w.]*/.exec(line.slice(i));
        if (m) {
          put('path', m[0].length);
        } else {
          put('arrow', 1);
        }
      }
    }
  }

  while (i < n) {
    const ch = line[i];
    const rest = line.slice(i);
    if (ch === ' ') {
      put('', 1);
      continue;
    }
    if (rest.startsWith('┄') || rest.startsWith('//')) {
      put('comment', n - i);
      return out;
    }
    if (ch === '"') {
      const m = /^"(?:[^"\\]|\\.)*"?/.exec(rest);
      put('string', m ? m[0].length : 1);
      continue;
    }
    const numMatch = /^-?\d+(?:_\d+)*/.exec(rest);
    if (numMatch && (ch !== '-' || (i > 0 && /[\s([{:=,←→]/.test(line[i - 1])))) {
      put('number', numMatch[0].length);
      expectOut = false;
      expectPath = false;
      continue;
    }
    const wordMatch = /^[A-Za-z_]\w*/.exec(rest);
    if (wordMatch) {
      const w = wordMatch[0];
      const after = line.slice(i + w.length);
      let cls = '';
      if (expectGroup) cls = 'out';
      else if (w === 'true' || w === 'false') cls = 'number';
      else if (KEYWORDS.has(w) && !(expectOut && w !== 'auto')) cls = 'kw';
      else if (expectOut) cls = 'out';
      else if (expectPath) cls = BUILTIN_TYPES.has(w) ? 'type' : /^\s*\{/.test(after) ? 'out' : 'path';
      else if (expectCall) cls = 'call';
      else if (BUILTIN_TYPES.has(w)) cls = 'type';
      else if (after[0] === '(' || after[0] === '<') cls = 'call';

      put(cls, w.length);
      expectGroup = false;
      expectPath = false;
      expectOut = cls === 'kw' && w === 'outcome';
      expectCall = cls === 'kw' && (w === 'control' || w === 'function');
      if (expectOut) alt = true;
      continue;
    }
    if (rest.startsWith(':=')) {
      put('arrow', 2);
      continue;
    }
    if (ch === 'Δ') {
      put('glyph', 1);
      alt = true;
      expectOut = false;
      continue;
    }
    if (ch === '■' || ch === '□') {
      put('glyph', 1);
      expectOut = true;
      expectPath = false;
      continue;
    }
    if (ch === '→') {
      put('arrow', 1);
      expectPath = true;
      expectOut = false;
      continue;
    }
    if (ch === '←' || ch === '↦' || ch === '⇀') {
      put('arrow', 1);
      continue;
    }
    if (ch === '⊢' || ch === '⇐' || ch === '⊥') {
      put('proof', 1);
      expectOut = false;
      expectPath = false;
      continue;
    }
    if (ch === '&' || ch === '~' || ch === '▾' || ch === '∈') {
      put('own', 1);
      continue;
    }
    if (ch === '…') {
      put('arrow', 1);
      expectGroup = true;
      continue;
    }
    if (ch === '│') {
      put('rail', 1);
      expectOut = true;
      continue;
    }
    if (ch === '↻' || ch === '↑' || ch === '∀' || ch === '?') {
      put('glyph', 1);
      expectOut = false;
      expectPath = false;
      continue;
    }
    if (ch === ':' && depth === 0 && alt && line[i + 1] === ' ') {
      put('', 1);
      expectOut = true;
      continue;
    }
    if ('([{⟨'.includes(ch)) depth++;
    else if (')]}⟩'.includes(ch)) depth = Math.max(0, depth - 1);

    if (OPERATORS.has(ch)) {
      put('op', 1);
      continue;
    }
    if (ch === '∅') {
      put('number', 1);
      continue;
    }
    put(ch.charCodeAt(0) > 127 ? 'glyph' : '', 1);
  }

  return out;
}

let registered = false;
let currentControlsGetter: () => readonly ControlInfo[] = () => [];

export function setCompletionControlsProvider(fn: () => readonly ControlInfo[]): void {
  currentControlsGetter = fn;
}

export function registerVillanelleRailsLanguage(): void {
  if (registered) return;
  registered = true;

  monaco.languages.register({
    id: LANGUAGE_ID,
    extensions: ['.rails', '.vn2', '.txt', '.core'],
    aliases: ['Villanelle Rails', 'villanelle'],
  });

  const stateless: monaco.languages.IState = {
    clone: () => stateless,
    equals: () => true,
  };

  monaco.languages.setTokensProvider(LANGUAGE_ID, {
    getInitialState: () => stateless,
    tokenize: (line: string) => ({
      tokens: tokenizeRailsLine(line),
      endState: stateless,
    }),
  });

  monaco.languages.setLanguageConfiguration(LANGUAGE_ID, {
    comments: {
      lineComment: '┄',
    },
    brackets: [
      ['{', '}'],
      ['(', ')'],
      ['[', ']'],
      ['⟨', '⟩'],
    ],
    autoClosingPairs: [
      { open: '{', close: '}' },
      { open: '(', close: ')' },
      { open: '"', close: '"', notIn: ['string'] },
    ],
    surroundingPairs: [
      { open: '{', close: '}' },
      { open: '(', close: ')' },
      { open: '[', close: ']' },
      { open: '"', close: '"' },
    ],
  });

  // Define every Halcyon gallery + legacy theme directly from its canonical 35-token record.
  for (const theme of HALCYON_THEMES) {
    monaco.editor.defineTheme(`halcyon-${theme.id}`, buildHalcyonMonacoTheme(theme));
  }

  // Keep `vn-dark` / `vn-light` aliases mapped to Carbon Optics and Genera Ivory.
  monaco.editor.defineTheme('vn-dark', buildHalcyonMonacoTheme(HALCYON_THEMES[0]));
  const lightFallback = HALCYON_THEMES.find((t) => t.id === 'genera') ?? HALCYON_THEMES[0];
  monaco.editor.defineTheme('vn-light', buildHalcyonMonacoTheme(lightFallback));

  // Completion provider: `\abbr` backslash glyphs, scaffolds, and known controls!
  monaco.languages.registerCompletionItemProvider(LANGUAGE_ID, {
    triggerCharacters: ['\\', 'Δ'],
    provideCompletionItems(model, position) {
      const line = model.getLineContent(position.lineNumber);
      const before = line.slice(0, position.column - 1);
      const suggestions: monaco.languages.CompletionItem[] = [];

      // 1. Backslash `\abbr` completions
      const bsMatch = /\\[A-Za-z0-9]*$/.exec(before);
      if (bsMatch) {
        const startCol = position.column - bsMatch[0].length;
        const range = new monaco.Range(
          position.lineNumber,
          startCol,
          position.lineNumber,
          position.column,
        );
        for (const [abbr, glyph] of Object.entries(BACKSLASH_GLYPH_MAP)) {
          suggestions.push({
            label: `${abbr}  →  ${glyph}`,
            kind: monaco.languages.CompletionItemKind.Operator,
            insertText: glyph,
            filterText: abbr,
            range,
            detail: `Insert Rails glyph ${glyph}`,
          });
        }
        return { suggestions };
      }

      const word = model.getWordUntilPosition(position);
      const range = new monaco.Range(
        position.lineNumber,
        word.startColumn,
        position.lineNumber,
        word.endColumn,
      );

      // 2. [G8] word shortcuts
      for (const [kw, glyph] of Object.entries(WORD_GLYPH_MAP)) {
        suggestions.push({
          label: `${kw} (${glyph.trim()})`,
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: glyph,
          filterText: kw,
          range,
          detail: '[G8] Rails glyph',
        });
      }

      // 3. Structural Snippets
      suggestions.push(
        {
          label: 'scaffold: control',
          kind: monaco.languages.CompletionItemKind.Snippet,
          insertText:
            'control ${1:name}(${2:x}: ${3:u32}) ■ ${4:done} {${5:value}: ${3:u32}}\n│ ■ ${4:done} {${2:x}}\n╵',
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          range,
          detail: 'Control declaration with Rails body',
        },
        {
          label: 'scaffold: loop + invariant (↻)',
          kind: monaco.languages.CompletionItemKind.Snippet,
          insertText:
            '↻ ${1:step}(${2:i}: ${3:usize} := ${4:0})\n│ ║ ⊢ ${5:i ≤ n}\n│ ║ ? ${6:i = n} → □\n│ ║ ↑ ${1:step}(${2:i} + 1)',
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          range,
          detail: 'Bounded loop with ║ rail and ⊢ invariant',
        },
        {
          label: 'scaffold: tasks spawn & drain',
          kind: monaco.languages.CompletionItemKind.Snippet,
          insertText:
            '~${1:pool}: tasks<${2:worker}> := tasks()\n│ spawn ${2:worker}(${3:arg}) into ${1:pool}\n│ ↻ drain\n│ ║ Δ await next ${1:pool}: ${4:ok} {${5:val}} │ empty → □\n│ ║ ↑ drain',
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          range,
          detail: 'Slice 4 structured concurrency task pool',
        },
      );

      // 4. Contract-aware control call completions
      for (const ctrl of currentControlsGetter()) {
        const paramsSig = ctrl.parameters.map((p) => `${p.name}: ${p.ty}`).join(', ');
        const snippetArgs = ctrl.parameters
          .map((p, idx) => {
            const prefix =
              p.passMode === 'exclusive' ? '~' : p.passMode === 'move_must' ? '▾' : '';
            return `${prefix}\${${idx + 1}:${p.name}}`;
          })
          .join(', ');
        const outcomesSig = ctrl.contract.map((a) => a.name).join(' │ ');
        suggestions.push({
          label: ctrl.name,
          kind: ctrl.isExtern
            ? monaco.languages.CompletionItemKind.Interface
            : monaco.languages.CompletionItemKind.Function,
          insertText: `${ctrl.name}(${snippetArgs})`,
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          range,
          detail: `(${paramsSig}) ■ ${outcomesSig}`,
        });
      }

      return { suggestions };
    },
  });
}
