/**
 * Context-aware [G8] ASCII-to-Rails glyph transliteration engine + `\abbr`
 * shortcuts + single-Backspace revert state.
 */

export interface TransliterationMatch {
  /** 1-based start column on `lineNumber` to replace */
  startCol: number;
  /** 1-based end column on `lineNumber` to replace */
  endCol: number;
  /** Replacement glyph string */
  replacement: string;
  /** Exact ASCII text that was replaced (for single-Backspace revert) */
  originalAscii: string;
}

export interface RevertRecord {
  lineNumber: number;
  startCol: number;
  endColAfterReplace: number;
  originalAscii: string;
}

export interface LexicalContext {
  inString: boolean;
  inComment: boolean;
  isDirectiveLine: boolean;
}

/**
 * Inspects `line[0..col0]` (0-based exclusive index) to determine if the cursor
 * is inside a string literal `"..."`, a `┄` / `//` comment, or a `//!` directive.
 */
export function getLexicalContext(line: string, col0: number): LexicalContext {
  const trimmed = line.trimStart();
  if (trimmed.startsWith('//!')) {
    return { inString: false, inComment: true, isDirectiveLine: true };
  }
  let inString = false;
  for (let i = 0; i < Math.min(col0, line.length); i++) {
    const ch = line[i];
    if (inString) {
      if (ch === '\\') {
        i++; // skip escaped character
      } else if (ch === '"') {
        inString = false;
      }
      continue;
    }
    if (ch === '"') {
      inString = true;
      continue;
    }
    if (ch === '┄') {
      return { inString: false, inComment: true, isDirectiveLine: false };
    }
    if (ch === '/' && line[i + 1] === '/' && i + 1 < col0) {
      return {
        inString: false,
        inComment: true,
        isDirectiveLine: line[i + 2] === '!',
      };
    }
  }
  return { inString, inComment: false, isDirectiveLine: false };
}

/** Keywords after which the NEXT identifier is a user-defined declaration/field name, NOT a [G8] keyword. */
const DECL_NAME_PREDECESSORS = new Set([
  'control',
  'function',
  'outcome',
  'struct',
  'variant',
  'resource',
  'trait',
  'protocol',
  'as',
  'into',
  'cancel',
]);

/**
 * [G8] word-to-glyph replacements triggered when the user types a trailing Space.
 * Note `move ` -> `▾` intentionally omits a trailing space because canonical Rails
 * attaches `▾` directly to the moved operand (`▾file`, `■ ▾result`, `[U11]`).
 */
export const WORD_GLYPH_MAP: Readonly<Record<string, string>> = {
  delta: 'Δ ',
  exit: '■ ',
  exits: '■ ',
  leave: '□ ',
  loop: '↻ ',
  again: '↑ ',
  where: '⊢ ',
  when: '⇐ ',
  impossible: '⊥ ',
  move: '▾',
};

/**
 * Backslash `\abbr` triggers (triggered on trailing Space or Tab).
 */
export const BACKSLASH_GLYPH_MAP: Readonly<Record<string, string>> = {
  '\\d': 'Δ',
  '\\delta': 'Δ',
  '\\to': '→',
  '\\gets': '←',
  '\\ex': '■',
  '\\exit': '■',
  '\\lv': '□',
  '\\leave': '□',
  '\\lp': '↻',
  '\\loop': '↻',
  '\\ag': '↑',
  '\\again': '↑',
  '\\fa': '∀',
  '\\forall': '∀',
  '\\in': '∈',
  '\\pr': '⊢',
  '\\vdash': '⊢',
  '\\where': '⊢',
  '\\wh': '⇐',
  '\\when': '⇐',
  '\\bot': '⊥',
  '\\mv': '▾',
  '\\move': '▾',
  '\\map': '⇀',
  '\\mapsto': '↦',
  '\\0': '∅',
  '\\emp': '∅',
  '\\div': '÷',
  '\\not': '¬',
  '\\neg': '¬',
  '\\le': '≤',
  '\\ge': '≥',
  '\\ne': '≠',
  '\\and': '∧',
  '\\or': '∨',
  '\\dots': '…',
  '\\la': '⟨',
  '\\ra': '⟩',
  '\\rail': '│',
  '\\drail': '║',
  '\\srail': '┆',
  '\\junc': '╞═',
  '\\ljunc': '╠═',
  '\\end': '╵',
};

/**
 * Ordered operator ligatures checked immediately after a character is inserted
 * into `line` ending at 1-based `cursorCol` (`line.slice(0, cursorCol - 1)`).
 */
const SYMBOL_LIGATURES: ReadonlyArray<readonly [string, string]> = [
  ['|->', '↦'],
  ['|→', '↦'], // handles `|-` followed by `>` if `->` fired on an earlier edit
  ['=>', '→'],
  ['->', '→'],
  ['<-', '←'],
  ['!=', '≠'],
  ['<=', '≤'],
  ['>=', '≥'],
  ['&&', '∧'],
  ['||', '∨'],
];

function previousWordBefore(prefix: string): string | null {
  const trimmed = prefix.trimEnd();
  // Member access `foo.delta ` or `read.exit ` must NEVER transliterate!
  if (trimmed.endsWith('.')) return '.';
  const m = /([A-Za-z_]\w*)$/.exec(trimmed);
  return m ? m[1] : null;
}

/**
 * Evaluates `line` right after an edit that left the cursor at 1-based `cursorCol`
 * (i.e. `cursorCol - 1` characters precede the cursor on `line`).
 * Returns a `TransliterationMatch` if a context-valid replacement applies.
 */
export function matchAutoTransliteration(
  line: string,
  cursorCol: number,
): TransliterationMatch | null {
  const col0 = cursorCol - 1;
  if (col0 <= 0 || col0 > line.length) return null;

  const before = line.slice(0, col0);

  // Special check for `// ` -> `┄ ` BEFORE `getLexicalContext` marks `// ` as comment!
  // Never touch `//!` test directives!
  if (before.endsWith('// ') && !before.endsWith('/// ')) {
    const preSlash = before.slice(0, -3);
    const preCtx = getLexicalContext(line, preSlash.length);
    if (!preCtx.inString && !preCtx.inComment) {
      return {
        startCol: col0 - 3 + 1,
        endCol: cursorCol,
        replacement: '┄ ',
        originalAscii: '// ',
      };
    }
  }

  const ctx = getLexicalContext(line, col0);
  if (ctx.inString || ctx.inComment || ctx.isDirectiveLine) {
    return null;
  }

  // 1. Backslash `\abbr ` (triggered when followed by space)
  if (before.endsWith(' ')) {
    const bsMatch = /(\\[A-Za-z0-9]+)\s$/.exec(before);
    if (bsMatch) {
      const key = bsMatch[1];
      const glyph = BACKSLASH_GLYPH_MAP[key];
      if (glyph) {
        return {
          startCol: col0 - bsMatch[0].length + 1,
          endCol: cursorCol,
          replacement: glyph,
          originalAscii: bsMatch[0],
        };
      }
    }
  }

  // 2. Symbol ligatures (`=>`, `->`, `!=`, `<=`, `>=`, `&&`, `||`, `|->`)
  for (const [ascii, glyph] of SYMBOL_LIGATURES) {
    if (before.endsWith(ascii)) {
      const orig = ascii === '|→' ? '|->' : ascii;
      return {
        startCol: col0 - ascii.length + 1,
        endCol: cursorCol,
        replacement: glyph,
        originalAscii: orig,
      };
    }
  }

  // `..` right before an identifier on a contract/arm line (`│ ..storage_error` -> `│ …storage_error`)
  const spreadMatch = /(?:■|│|\|)\s*(\.\.)([A-Za-z_])$/.exec(before);
  if (spreadMatch) {
    const dotStart0 = col0 - 3;
    return {
      startCol: dotStart0 + 1,
      endCol: dotStart0 + 3,
      replacement: '…',
      originalAscii: '..',
    };
  }

  // Single `| ` separator on a `■` contract line or horizontal `Δ ...:` arm line -> `│ `
  if (before.endsWith(' | ') && (before.includes('■') || /Δ\s+[^:]+:/.test(before))) {
    return {
      startCol: col0 - 2 + 1,
      endCol: cursorCol,
      replacement: '│ ',
      originalAscii: '| ',
    };
  }

  // 3. Contextual `[G8]` keyword + Space (`delta `, `exit `, `move `, `where `, ...)
  if (before.endsWith(' ')) {
    const wordMatch = /(^|[^A-Za-z0-9_\\])([a-z]+) $/.exec(before);
    if (wordMatch) {
      const word = wordMatch[2];
      const glyph = WORD_GLYPH_MAP[word];
      if (glyph) {
        const wordStart0 = col0 - word.length - 1;
        const prefixBeforeWord = before.slice(0, wordStart0);
        const prevWord = previousWordBefore(prefixBeforeWord);
        if (prevWord === '.' || (prevWord && DECL_NAME_PREDECESSORS.has(prevWord))) {
          return null;
        }
        // `when ` only applies as outcome condition (`■ ... when `) and `where ` as `⊢`
        return {
          startCol: wordStart0 + 1,
          endCol: cursorCol,
          replacement: glyph,
          originalAscii: `${word} `,
        };
      }
    }
  }

  return null;
}
