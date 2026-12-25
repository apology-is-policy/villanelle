import type { ControlInfo } from '../worker/types';

export interface TextReplacement {
  startLine: number; // 1-based
  startCol: number;  // 1-based
  endLine: number;
  endCol: number;
  text: string;
}

export interface SmartEditPlan {
  edits: TextReplacement[];
  cursorLine: number;
  cursorCol: number;
  /**
   * Optional intermediate edit applied right before `edits` (separated by an
   * undo stop) so that pressing Ctrl+Z / Backspace after contract-arm expansion
   * reverts cleanly to a single blank `│ └ ` arm.
   */
  undoStopBefore?: SmartEditPlan;
}

export type TerminalKind =
  | 'none'
  | 'body'
  | 'loop'
  | 'block'
  | 'junction'
  | 'junctionLoop'
  | 'branch'
  | 'branchLast'
  | 'end';

export interface ParsedRailLine {
  indent: string;
  /** Prefix tokens in order, e.g. `['│', '║', '┆']` or `['│', '╠═']`. */
  tokens: string[];
  /** Continuing vertical spine for a normal next line at the same level, with trailing space. */
  continuingSpine: string;
  /** Parent spine one level outside a terminal `├`/`└`/`┆`/`║`, with trailing space. */
  parentSpine: string;
  terminal: TerminalKind;
  /** 1-based column where content starts (after rail prefix and its single separating space). */
  contentCol: number;
  content: string;
}

const RAIL_TOKENS = ['╞═', '╠═', '├', '└', '│', '║', '┆', '╵'] as const;

export function parseRailLine(line: string): ParsedRailLine {
  let i = 0;
  const n = line.length;
  let indent = '';
  // Leading 2-space indent inside `trait` / `implement` ([Y3]), or `  ┆` under `└`
  while (i < n && line[i] === ' ') {
    i++;
  }
  const leadingSpaces = i;

  const tokens: string[] = [];
  let cursor = i;
  // Special case: `  ┆` under a `└` arm at top-level or inside `│   ┆`
  if (leadingSpaces >= 2 && cursor < n) {
    // Inside `implement`, declarations are indented by 2 spaces (`  │ ...`).
    // Under a top-level `outcome` `└` arm block, `  ┆` can also appear.
    indent = line.slice(0, 2);
    if (leadingSpaces > 2) {
      // Extra pairs of spaces stand in for finished `└` columns (`  ┆`)
      const extraPairs = Math.floor((leadingSpaces - 2) / 2);
      for (let k = 0; k < extraPairs; k++) tokens.push(' ');
    }
  }

  while (cursor < n) {
    let matched: string | null = null;
    for (const tok of RAIL_TOKENS) {
      if (line.startsWith(tok, cursor)) {
        matched = tok;
        break;
      }
    }
    if (!matched) break;
    tokens.push(matched);
    cursor += matched.length;

    if (matched === '╞═' || matched === '╠═' || matched === '╵') {
      if (line[cursor] === ' ') cursor++;
      break;
    }

    // Count spaces after this rail token; `│   ┆` has 3 spaces (= 1 sep + 1 blank `└` column)
    let sp = 0;
    while (cursor + sp < n && line[cursor + sp] === ' ') sp++;
    if (sp === 0) break;
    cursor += 1; // consume the single separator space after the token
    let rem = sp - 1;
    // Only treat pairs of spaces as blank `└` columns if another rail token follows!
    let nextIsRail = false;
    for (const tok of RAIL_TOKENS) {
      if (line.startsWith(tok, cursor + rem)) {
        nextIsRail = true;
        break;
      }
    }
    if (nextIsRail) {
      while (rem >= 2) {
        tokens.push(' ');
        cursor += 2;
        rem -= 2;
      }
      cursor += rem;
    } else {
      break;
    }
  }

  if (tokens.length === 0) {
    return {
      indent: line.slice(0, leadingSpaces),
      tokens: [],
      continuingSpine: '',
      parentSpine: '',
      terminal: 'none',
      contentCol: leadingSpaces + 1,
      content: line.slice(leadingSpaces),
    };
  }

  const last = tokens[tokens.length - 1];
  let terminal: TerminalKind = 'body';
  if (last === '║') terminal = 'loop';
  else if (last === '┆') terminal = 'block';
  else if (last === '╞═') terminal = 'junction';
  else if (last === '╠═') terminal = 'junctionLoop';
  else if (last === '├') terminal = 'branch';
  else if (last === '└') terminal = 'branchLast';
  else if (last === '╵') terminal = 'end';

  const formatTokens = (toks: string[]): string => {
    if (toks.length === 0) return '';
    return indent + toks.map((t) => (t === ' ' ? '  ' : `${t} `)).join('');
  };

  let continuingToks: string[];
  let parentToks: string[];

  if (terminal === 'junction') {
    continuingToks = [...tokens.slice(0, -1), '│', '┆'];
    parentToks = [...tokens.slice(0, -1), '│'];
  } else if (terminal === 'junctionLoop') {
    continuingToks = [...tokens.slice(0, -1), '║', '┆'];
    parentToks = [...tokens.slice(0, -1), '║'];
  } else if (terminal === 'branch') {
    continuingToks = [...tokens];
    parentToks = tokens.slice(0, -1);
  } else if (terminal === 'branchLast') {
    continuingToks = [...tokens];
    parentToks = tokens.slice(0, -1);
  } else if (terminal === 'end') {
    continuingToks = [];
    parentToks = [];
  } else {
    continuingToks = [...tokens];
    parentToks = tokens.slice(0, -1);
  }

  return {
    indent,
    tokens,
    continuingSpine: formatTokens(continuingToks),
    parentSpine: formatTokens(parentToks),
    terminal,
    contentCol: cursor + 1,
    content: line.slice(cursor),
  };
}

const BODY_HEAD_RE =
  /^(\s*)(?:pub\s+)?(?:async\s+)?(?:control|contingency|trait|implement|policy)\b/;
const OUTCOME_HEAD_RE = /^(\s*)(?:pub\s+)?outcome\s+[A-Za-z_]\w*\s*$/;

function extractDeltaCallee(content: string): string | null {
  // Matches `Δ open(path)`, `■ Δ load(...)`, `Δ await connect(...)`, `Δ run fetch(...)`
  const m = /^(?:■\s+)?Δ\s+(?:await\s+(?:next\s+)?|run\s+)?([A-Za-z_][\w.]*)\s*\(/.exec(
    content.trim(),
  );
  return m ? m[1] : null;
}

function findMatchingControl(
  callee: string,
  controls: readonly ControlInfo[],
): ControlInfo | undefined {
  const exact = controls.find((c) => c.name === callee || c.coreName === callee);
  if (exact) return exact;
  const short = callee.includes('.') ? callee.split('.').pop()! : callee;
  return controls.find(
    (c) => c.name === short || c.coreName.endsWith(`__${short}`),
  );
}

/**
 * Computes the structural Smart Rails action when the user presses `Enter`
 * at `(lineNumber, column)` (1-based). Returns `null` if standard Monaco
 * newline behavior should run instead.
 */
export function computeEnterAction(
  lines: readonly string[],
  lineNumber: number,
  column: number,
  controls: readonly ControlInfo[] = [],
): SmartEditPlan | null {
  const line = lines[lineNumber - 1] ?? '';
  const beforeCursor = line.slice(0, column - 1);
  const afterCursor = line.slice(column - 1);
  const parsed = parseRailLine(line);

  // 1. Header lines without rails (`control ...`, `outcome ...`) when cursor is at end of line
  if (parsed.terminal === 'none' && afterCursor.trim() === '') {
    const trimmed = line.trim();
    if (
      OUTCOME_HEAD_RE.test(line) &&
      !trimmed.includes(':') &&
      !trimmed.endsWith('{')
    ) {
      const indentMatch = /^(\s*)/.exec(line);
      const ind = indentMatch ? indentMatch[1] : '';
      const insert = `\n${ind}└ `;
      return {
        edits: [
          {
            startLine: lineNumber,
            startCol: line.length + 1,
            endLine: lineNumber,
            endCol: line.length + 1,
            text: insert,
          },
        ],
        cursorLine: lineNumber + 1,
        cursorCol: ind.length + 3,
      };
    }

    // Check if we're at the end of a single- or multi-line `control` / `contingency` signature
    let headerIndent: string | null = null;
    if (
      BODY_HEAD_RE.test(line) &&
      !trimmed.startsWith('extern ') &&
      !trimmed.endsWith('{') &&
      !trimmed.endsWith(',') &&
      !trimmed.endsWith('(') &&
      !trimmed.endsWith('<')
    ) {
      headerIndent = (/^(\s*)/.exec(line)?.[1] ?? '');
    } else if (
      /^\s{2,}(?:⊢|■|uses\b)/.test(line) &&
      !trimmed.endsWith('{') &&
      !trimmed.endsWith(',')
    ) {
      // Multi-line signature continuation (`    ■ ok`, `    uses io`)
      for (let up = lineNumber - 2; up >= Math.max(0, lineNumber - 10); up--) {
        const prev = lines[up] ?? '';
        if (parseRailLine(prev).terminal !== 'none') break;
        const m = BODY_HEAD_RE.exec(prev);
        if (m && !prev.trim().startsWith('extern ')) {
          headerIndent = m[1];
          break;
        }
      }
    }

    if (headerIndent !== null) {
      const nextLine = lines[lineNumber] ?? '';
      const nextParsed = parseRailLine(nextLine);
      const alreadyHasBody = nextParsed.terminal !== 'none';
      const railLine = `${headerIndent}│ `;
      const insert = alreadyHasBody ? `\n${railLine}` : `\n${railLine}\n${headerIndent}╵`;
      return {
        edits: [
          {
            startLine: lineNumber,
            startCol: line.length + 1,
            endLine: lineNumber,
            endCol: line.length + 1,
            text: insert,
          },
        ],
        cursorLine: lineNumber + 1,
        cursorCol: railLine.length + 1,
      };
    }

    return null;
  }

  if (parsed.terminal === 'none' || parsed.terminal === 'end') {
    return null;
  }

  // If cursor is strictly inside the rail prefix itself, insert a blank rail line above
  if (column < parsed.contentCol) {
    const spineTrim = parsed.parentSpine || `${parsed.indent}│ `;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: 1,
          endLine: lineNumber,
          endCol: 1,
          text: `${spineTrim.trimEnd()}\n`,
        },
      ],
      cursorLine: lineNumber + 1,
      cursorCol: column + 1,
    };
  }

  const contentTrim = parsed.content.trim();

  // 2. Pressing Enter on an EMPTY rail line ALWAYS continues the current rail ([Y9]):
  //    writes a clean trailing-space-free blank rail on this line and continues below.
  //    Never silently jumps out of a rail; outdenting is explicit via Shift+Tab / Shift+Backspace.
  if (contentTrim === '' && afterCursor === '') {
    const cleanBlank =
      parsed.terminal === 'branch' || parsed.terminal === 'branchLast'
        ? parsed.parentSpine.trimEnd()
        : parsed.continuingSpine.trimEnd();
    const nextSpine =
      parsed.terminal === 'branch' || parsed.terminal === 'branchLast'
        ? `${parsed.parentSpine}└ `
        : parsed.continuingSpine;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `${cleanBlank}\n${nextSpine}`,
        },
      ],
      cursorLine: lineNumber + 1,
      cursorCol: nextSpine.length + 1,
    };
  }

  // Splitting mid-line keeps the trailing text on the new rail line
  const leftContent = beforeCursor.slice(parsed.contentCol - 1);
  const rightContent = afterCursor;
  const leftTrim = leftContent.trim();

  // 3. Loop header `↻ name(...)` -> step into `║ `
  if (rightContent.trim() === '' && /^↻\b|^↻\s/.test(leftTrim)) {
    const loopSpine = `${parsed.continuingSpine}║ `;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: column,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `\n${loopSpine}`,
        },
      ],
      cursorLine: lineNumber + 1,
      cursorCol: loopSpine.length + 1,
    };
  }

  // 4. Test or arm ending with `→` (block opener `[Y6]`, `[Y7]`)
  if (rightContent.trim() === '' && (leftTrim.endsWith('→') || leftTrim.endsWith('=>'))) {
    let blockSpine: string;
    if (parsed.terminal === 'branch') {
      blockSpine = `${parsed.parentSpine}│ ┆ `;
    } else if (parsed.terminal === 'branchLast') {
      blockSpine = `${parsed.parentSpine}  ┆ `;
    } else {
      blockSpine = `${parsed.continuingSpine}┆ `;
    }
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: column,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `\n${blockSpine}`,
        },
      ],
      cursorLine: lineNumber + 1,
      cursorCol: blockSpine.length + 1,
    };
  }

  // 5. Path junction `╞═ mask` vs inline `╞═ mask: stmt` (`[Y5]`)
  if (parsed.terminal === 'junction' || parsed.terminal === 'junctionLoop') {
    const colonIdx = leftContent.indexOf(':');
    const hasInlineStmt =
      colonIdx >= 0 && leftContent.slice(colonIdx + 1).trim().length > 0;
    const nextSpine = hasInlineStmt ? parsed.parentSpine : parsed.continuingSpine;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: column,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `\n${nextSpine}${rightContent}`,
        },
      ],
      cursorLine: lineNumber + 1,
      cursorCol: nextSpine.length + 1,
    };
  }

  // 6. Vertical `Δ call(...)` head (no horizontal `:` arms)
  if (
    rightContent.trim() === '' &&
    /^(?:■\s+)?Δ\s/.test(leftTrim) &&
    !leftTrim.includes(':')
  ) {
    // Check if vertical arms already exist right below
    const nextLine = lines[lineNumber] ?? '';
    const nextParsed = parseRailLine(nextLine);
    const alreadyHasArms =
      nextParsed.terminal === 'branch' || nextParsed.terminal === 'branchLast';

    if (!alreadyHasArms) {
      const singleArmSpine = `${parsed.continuingSpine}└ `;
      const singlePlan: SmartEditPlan = {
        edits: [
          {
            startLine: lineNumber,
            startCol: column,
            endLine: lineNumber,
            endCol: line.length + 1,
            text: `\n${singleArmSpine}`,
          },
        ],
        cursorLine: lineNumber + 1,
        cursorCol: singleArmSpine.length + 1,
      };

      const callee = extractDeltaCallee(leftTrim);
      const ctrl = callee ? findMatchingControl(callee, controls) : undefined;
      if (ctrl && ctrl.contract.length > 0) {
        const armHeads = ctrl.contract.map((alt) => {
          if (alt.fields.length === 0) return alt.name;
          return `${alt.name} {${alt.fields.map((f) => f.name).join(', ')}}`;
        });
        const maxHeadLen = Math.max(...armHeads.map((h) => h.length));
        const armLines = ctrl.contract.map((alt, idx) => {
          const isLast = idx === ctrl.contract.length - 1;
          const branchGlyph = isLast ? '└' : '├';
          const head = armHeads[idx];
          if (idx === 0 && ctrl.contract.length > 1) {
            // Primary happy-path outcome continues onto the main rail by default
            return `${parsed.continuingSpine}${branchGlyph} ${head}`;
          }
          const pad = ' '.repeat(Math.max(1, maxHeadLen - head.length + 1));
          if (alt.name === 'cancelled') {
            return `${parsed.continuingSpine}${branchGlyph} ${head}${pad}→ ■`;
          }
          return `${parsed.continuingSpine}${branchGlyph} ${head}${pad}→ `;
        });

        // Place cursor at the end of the first `→ ` target (or end of arm 1 if only 1 outcome)
        const targetIdx = ctrl.contract.length > 1 ? 1 : 0;
        const fullInsert = '\n' + armLines.join('\n');
        return {
          undoStopBefore: singlePlan,
          edits: [
            {
              startLine: lineNumber + 1,
              startCol: 1,
              endLine: lineNumber + 1,
              endCol: singleArmSpine.length + 1,
              text: armLines.join('\n'),
            },
          ],
          cursorLine: lineNumber + 1 + targetIdx,
          cursorCol: armLines[targetIdx].length + 1,
          // Keep fullInsert metadata via undoStopBefore -> edits chain
          ...(fullInsert ? {} : {}),
        };
      }

      return singlePlan;
    }
  }

  // 6b. [Y7] Marked arm (`├ ` / `└ `) ending with an open list/payload (`{`, `(`, `[`, `,`)
  //     continues on its body rail four spaces in from the arm head (`parentSpine + 6 spaces`).
  if (
    (parsed.terminal === 'branch' || parsed.terminal === 'branchLast') &&
    rightContent.trim() === '' &&
    /[{(\[,]$/.test(leftTrim)
  ) {
    const contSpine = `${parsed.parentSpine}      `;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: line.length + 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `\n${contSpine}`,
        },
      ],
      cursorLine: lineNumber + 1,
      cursorCol: contSpine.length + 1,
    };
  }

  // 7. Pressing Enter on a `└ ...` arm -> promote `└` to `├` (and any `  ┆` child lines to `│ ┆`), add new `└ `
  if (parsed.terminal === 'branchLast' && rightContent.trim() === '') {
    const edits: TextReplacement[] = [];
    const branchPos = line.lastIndexOf('└', parsed.contentCol);
    if (branchPos >= 0) {
      edits.push({
        startLine: lineNumber,
        startCol: branchPos + 1,
        endLine: lineNumber,
        endCol: branchPos + 2,
        text: '├',
      });
    }
    const nextArmSpine = `${parsed.parentSpine}└ `;
    edits.push({
      startLine: lineNumber,
      startCol: line.length + 1,
      endLine: lineNumber,
      endCol: line.length + 1,
      text: `\n${nextArmSpine}`,
    });
    return {
      edits,
      cursorLine: lineNumber + 1,
      cursorCol: nextArmSpine.length + 1,
    };
  }

  // 8. Pressing Enter on a `├ ...` arm -> insert another `├ ` arm right below
  if (parsed.terminal === 'branch' && rightContent.trim() === '') {
    const nextArmSpine = `${parsed.parentSpine}├ `;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: line.length + 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `\n${nextArmSpine}`,
        },
      ],
      cursorLine: lineNumber + 1,
      cursorCol: nextArmSpine.length + 1,
    };
  }

  // 9. Standard rail continuation
  const nextSpine = parsed.continuingSpine;
  return {
    edits: [
      {
        startLine: lineNumber,
        startCol: column,
        endLine: lineNumber,
        endCol: line.length + 1,
        text: `\n${nextSpine}${rightContent}`,
      },
    ],
    cursorLine: lineNumber + 1,
    cursorCol: nextSpine.length + 1,
  };
}

/**
 * Morphs `[` typed on an empty rail (`│ |` or `│ ║ |`) into `╞═ ` or `│ ╠═ ` (`[Y5]`).
 */
export function computeOpenBracketMorph(
  line: string,
  lineNumber: number,
  column: number,
): SmartEditPlan | null {
  const parsed = parseRailLine(line);
  if (parsed.content.trim() !== '' || column !== parsed.contentCol) {
    return null;
  }
  if (parsed.terminal === 'body') {
    const nextPrefix = `${parsed.parentSpine}╞═ `;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: nextPrefix,
        },
      ],
      cursorLine: lineNumber,
      cursorCol: nextPrefix.length + 1,
    };
  }
  if (parsed.terminal === 'loop') {
    const nextPrefix = `${parsed.parentSpine}╠═ `;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: nextPrefix,
        },
      ],
      cursorLine: lineNumber,
      cursorCol: nextPrefix.length + 1,
    };
  }
  return null;
}

/**
 * Explicit outdent (`Shift+Tab` or `Shift+Backspace`): pops one structural rail level
 * from anywhere on the line (`│ ║ ┆ ` -> `│ ║ ` -> `│ `, `╞═ ` -> `│ `, `│ └ ` -> `│ `
 * while restoring any prior empty sibling `├` back to `└`, or closing an unclosed empty
 * outermost `│ ` with `╵`).
 */
export function computeOutdentRail(
  lines: readonly string[],
  lineNumber: number,
  column: number,
): SmartEditPlan | null {
  const line = lines[lineNumber - 1] ?? '';
  const parsed = parseRailLine(line);
  if (parsed.terminal === 'none' || parsed.terminal === 'end') {
    return null;
  }

  const offsetInContent = Math.max(0, column - parsed.contentCol);

  if (parsed.terminal === 'junction') {
    const newPrefix = `${parsed.parentSpine}│ `;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `${newPrefix}${parsed.content}`,
        },
      ],
      cursorLine: lineNumber,
      cursorCol: newPrefix.length + 1 + offsetInContent,
    };
  }

  if (parsed.terminal === 'junctionLoop') {
    const newPrefix = `${parsed.parentSpine}║ `;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `${newPrefix}${parsed.content}`,
        },
      ],
      cursorLine: lineNumber,
      cursorCol: newPrefix.length + 1 + offsetInContent,
    };
  }

  if (parsed.tokens.length > 1) {
    const edits: TextReplacement[] = [];
    // If stepping out of an empty `└ ` arm and the line right above was `├ ...`, restore `├` -> `└`
    if (parsed.terminal === 'branchLast' && parsed.content.trim() === '' && lineNumber >= 2) {
      const prevLine = lines[lineNumber - 2] ?? '';
      const prevParsed = parseRailLine(prevLine);
      if (
        prevParsed.terminal === 'branch' &&
        prevParsed.tokens.length === parsed.tokens.length
      ) {
        const branchCharIdx = prevLine.lastIndexOf('├', prevParsed.contentCol);
        if (branchCharIdx >= 0) {
          edits.push({
            startLine: lineNumber - 1,
            startCol: branchCharIdx + 1,
            endLine: lineNumber - 1,
            endCol: branchCharIdx + 2,
            text: '└',
          });
        }
      }
    }

    const outerTokens = parsed.tokens.slice(0, -1);
    while (outerTokens.length > 0 && outerTokens[outerTokens.length - 1] === ' ') {
      outerTokens.pop();
    }
    const newSpine =
      outerTokens.length > 0
        ? parsed.indent + outerTokens.map((t) => `${t} `).join('')
        : `${parsed.indent}│ `;

    edits.push({
      startLine: lineNumber,
      startCol: 1,
      endLine: lineNumber,
      endCol: line.length + 1,
      text: `${newSpine}${parsed.content}`,
    });

    return {
      edits,
      cursorLine: lineNumber,
      cursorCol: newSpine.length + 1 + offsetInContent,
    };
  }

  // Outermost `│ ` (`tokens.length === 1`):
  // If empty and no closing `╵` exists below in this body, terminate the body with `╵`!
  if (parsed.content.trim() === '') {
    let hasClosingEndBelow = false;
    for (let i = lineNumber; i < lines.length; i++) {
      const below = parseRailLine(lines[i] ?? '');
      if (below.terminal === 'end') {
        hasClosingEndBelow = true;
        break;
      }
      if (below.terminal === 'none') {
        break;
      }
    }
    const replacement = hasClosingEndBelow ? parsed.indent : `${parsed.indent}╵`;
    return {
      edits: [
        {
          startLine: lineNumber,
          startCol: 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: replacement,
        },
      ],
      cursorLine: lineNumber,
      cursorCol: replacement.length + 1,
    };
  }

  // Non-empty outermost `│ stmt`: strip `│ ` so the user can dedent to top-level
  const stripped = `${parsed.indent}${parsed.content}`;
  return {
    edits: [
      {
        startLine: lineNumber,
        startCol: 1,
        endLine: lineNumber,
        endCol: line.length + 1,
        text: stripped,
      },
    ],
    cursorLine: lineNumber,
    cursorCol: parsed.indent.length + 1 + offsetInContent,
  };
}

/**
 * Plain `Backspace` at the rail edge (`column === contentCol`):
 * preserves rail continuity — never outdents an inner rail!
 * - On an empty `╞═ ` or `│ ╠═ ` junction, reverts back to `│ ` or `│ ║ `.
 * - Otherwise deletes the newline/rail prefix to join cleanly with the previous line.
 */
export function computePlainBackspace(
  lines: readonly string[],
  lineNumber: number,
  column: number,
): SmartEditPlan | null {
  const line = lines[lineNumber - 1] ?? '';
  const parsed = parseRailLine(line);
  if (parsed.terminal === 'none' || column !== parsed.contentCol) {
    return null;
  }

  // Pressing Backspace right after `[` morphed `│ ` -> `╞═ ` (or `│ ║ ` -> `│ ╠═ `)
  if (parsed.content === '' && (parsed.terminal === 'junction' || parsed.terminal === 'junctionLoop')) {
    return computeOutdentRail(lines, lineNumber, column);
  }

  // Join cleanly with previous line without leaving a stray rail prefix in the middle
  if (lineNumber >= 2) {
    const prevLine = lines[lineNumber - 2] ?? '';
    const joinedTail = parsed.content;
    const sep =
      prevLine.length > 0 &&
      joinedTail.length > 0 &&
      !prevLine.endsWith(' ') &&
      !joinedTail.startsWith(' ')
        ? ' '
        : '';
    return {
      edits: [
        {
          startLine: lineNumber - 1,
          startCol: prevLine.length + 1,
          endLine: lineNumber,
          endCol: line.length + 1,
          text: `${sep}${joinedTail}`,
        },
      ],
      cursorLine: lineNumber - 1,
      cursorCol: prevLine.length + 1 + sep.length,
    };
  }

  return null;
}

/**
 * Prefixes pasted multi-line plain code with the current line's rail spine.
 */
export function formatPastedTextForRail(
  currentLine: string,
  column: number,
  pasted: string,
): string | null {
  if (!pasted.includes('\n')) return null;
  const parsed = parseRailLine(currentLine);
  if (parsed.terminal === 'none' || parsed.terminal === 'end' || column < parsed.contentCol) {
    return null;
  }
  const rawLines = pasted.replace(/\r\n/g, '\n').split('\n');
  // If pasted text already carries its own Rails prefixes, leave it untouched!
  const nonEmptyTail = rawLines.slice(1).filter((l) => l.trim().length > 0);
  if (nonEmptyTail.length === 0) return null;
  if (nonEmptyTail.every((l) => parseRailLine(l).terminal !== 'none')) {
    return null;
  }
  const spine = parsed.continuingSpine;
  const out = rawLines.map((l, idx) => {
    if (idx === 0) return l;
    if (l.trim() === '') return spine.trimEnd();
    return `${spine}${l}`;
  });
  return out.join('\n');
}

/**
 * Pure helper for applying a `SmartEditPlan` to a multi-line string (used in unit tests).
 */
export function applySmartEditToText(source: string, plan: SmartEditPlan): {
  text: string;
  cursorLine: number;
  cursorCol: number;
} {
  let working = source;
  if (plan.undoStopBefore) {
    working = applySinglePlan(working, plan.undoStopBefore);
  }
  working = applySinglePlan(working, plan);
  return {
    text: working,
    cursorLine: plan.cursorLine,
    cursorCol: plan.cursorCol,
  };
}

function applySinglePlan(source: string, plan: SmartEditPlan): string {
  const lines = source.split('\n');
  const offsetOf = (ln: number, col: number): number => {
    let off = 0;
    for (let i = 0; i < ln - 1 && i < lines.length; i++) {
      off += lines[i].length + 1;
    }
    return off + (col - 1);
  };
  const sorted = [...plan.edits].sort((a, b) => {
    if (a.startLine !== b.startLine) return b.startLine - a.startLine;
    return b.startCol - a.startCol;
  });
  let text = source;
  for (const e of sorted) {
    const s = offsetOf(e.startLine, e.startCol);
    const end = offsetOf(e.endLine, e.endCol);
    text = text.slice(0, s) + e.text + text.slice(end);
  }
  return text;
}
