import './styles.css';
import * as monaco from 'monaco-editor/esm/vs/editor/editor.api';
import { setupMonacoEnvironment } from './monacoSetup';
import {
  LANGUAGE_ID,
  registerVillanelleRailsLanguage,
  setCompletionControlsProvider,
} from './rails/monarch';
import {
  computeEnterAction,
  computeOpenBracketMorph,
  computeOutdentRail,
  computePlainBackspace,
  formatPastedTextForRail,
  type SmartEditPlan,
} from './rails/smartRails';
import { matchAutoTransliteration, type RevertRecord } from './rails/transliterate';
import { Vn2Client } from './worker/client';
import type {
  AnalyzeResponse,
  CheckResponse,
  CompilerError,
  CompilerWarning,
  ControlInfo,
  EmitResponse,
  ReplayStep,
  RunDirectivesResponse,
  StepInteractiveResponse,
} from './worker/types';
import { EXAMPLES_CATALOG, WELCOME_SHOWOFF_RAILS, type ExampleEntry } from './examples/catalog';
import {
  DEFAULT_HALCYON_THEME_ID,
  DEFAULT_LIGHT_HALCYON_THEME_ID,
  HALCYON_THEMES,
  applyHalcyonCssTokens,
  monacoThemeNameFor,
  resolveHalcyonTheme,
  type HalcyonThemeGroup,
} from './ui/halcyonThemes';
import { decodeWorkspaceHash, encodeWorkspaceHash } from './ui/share';

setupMonacoEnvironment();
registerVillanelleRailsLanguage();

// ---------------------------------------------------------------------------
// Persistent State & Preferences
// ---------------------------------------------------------------------------

interface WorkspaceTab {
  id: string;
  name: string;
  content: string;
  modified: boolean;
  isPreview: boolean;
}

interface StoredPrefs {
  theme: string;
  lastDarkTheme: string;
  lastLightTheme: string;
  font: 'dejavu' | 'juliamono';
  joinedRails: boolean;
  autoGlyphs: boolean;
  showAssist: boolean;
}

const TABS_STORAGE_KEY = 'vn2-workbench-tabs-v1';
const PREFS_STORAGE_KEY = 'vn2-workbench-prefs-v1';

const prefs: StoredPrefs = (() => {
  const defaults: StoredPrefs = {
    theme: DEFAULT_HALCYON_THEME_ID,
    lastDarkTheme: DEFAULT_HALCYON_THEME_ID,
    lastLightTheme: DEFAULT_LIGHT_HALCYON_THEME_ID,
    font: 'dejavu',
    joinedRails: true,
    autoGlyphs: true,
    showAssist: true,
  };
  try {
    const raw = localStorage.getItem(PREFS_STORAGE_KEY);
    if (!raw) return defaults;
    const loaded = { ...defaults, ...JSON.parse(raw) } as StoredPrefs;
    const resolved = resolveHalcyonTheme(loaded.theme);
    loaded.theme = resolved.id;
    return loaded;
  } catch {
    return defaults;
  }
})();

function savePrefs(): void {
  try {
    localStorage.setItem(PREFS_STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage quota errors
  }
}

let tabs: WorkspaceTab[] = [];
let activeTabId = '';
let tabSeq = 1;

let knownControls: ControlInfo[] = [];
setCompletionControlsProvider(() => knownControls);

let lastAnalyze: AnalyzeResponse | null = null;
let lastCheck: CheckResponse | null = null;
let lastEmit: EmitResponse | null = null;
let activeInspectorTab: 'run' | 'proofs' | 'ir' = 'run';
let activeIrSubTab: 'llvm' | 'c' | 'core' | 'expanded' = 'llvm';

// Interactive Host Stepper state
let interactiveSteps: ReplayStep[] = [];
let interactiveEntryName = '';
let interactiveArgValues: Record<string, string> = {};

// Editor & Worker handles
let editor!: monaco.editor.IStandaloneCodeEditor;
let decorationCollection!: monaco.editor.IEditorDecorationsCollection;
let stepLineCollection!: monaco.editor.IEditorDecorationsCollection;
let isProgrammaticEdit = false;
let lastRevert: RevertRecord | null = null;

let analyzeTimer: number | null = null;
let checkTimer: number | null = null;
let analysisEpoch = 0;

const client = new Vn2Client();

// ---------------------------------------------------------------------------
// DOM Helpers
// ---------------------------------------------------------------------------

const $ = <T extends HTMLElement = HTMLElement>(id: string): T =>
  document.getElementById(id) as T;

function toast(msg: string, ms = 2600): void {
  const el = $('statusToast');
  el.textContent = msg;
  if (ms > 0) {
    window.setTimeout(() => {
      if (el.textContent === msg) el.textContent = '';
    }, ms);
  }
}

function escHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

// ---------------------------------------------------------------------------
// Glyph & Scaffold Assist Strip
// ---------------------------------------------------------------------------

const GLYPH_CHIPS: ReadonlyArray<{ sym: string; insert: string; hint: string; title: string }> = [
  { sym: 'Δ', insert: 'Δ ', hint: 'delta', title: 'Decision on outcome (type `delta `)' },
  { sym: '■', insert: '■ ', hint: 'exit', title: 'Exit control with outcome (type `exit `)' },
  { sym: '→', insert: '→ ', hint: '=>', title: 'Route to path or exit (type `=>` or `->`)' },
  { sym: '╞═', insert: '╞═ ', hint: '[', title: 'Path junction label (press `[` on empty rail)' },
  { sym: '⊢', insert: '⊢ ', hint: 'where', title: 'Precondition / invariant / obligation (`where `)' },
  { sym: '⇐', insert: '⇐ ', hint: 'when', title: 'Postcondition on outcome (`when `)' },
  { sym: '↻', insert: '↻ ', hint: 'loop', title: 'Loop header (`loop `)' },
  { sym: '↑', insert: '↑ ', hint: 'again', title: 'Next iteration (`again `)' },
  { sym: '□', insert: '□', hint: 'leave', title: 'Leave loop (`leave `)' },
  { sym: '▾', insert: '▾', hint: 'move', title: 'Move linear obligation (`move `)' },
  { sym: '⊥', insert: '⊥', hint: 'impossible', title: 'Proved unreachable arm (`impossible `)' },
  { sym: '∀', insert: '∀ ', hint: '\\fa', title: 'For-each traversal (`\\fa `)' },
  { sym: '∈', insert: '∈ ', hint: '\\in', title: 'In collection / borrow origin (`\\in `)' },
  { sym: '⇀', insert: '⇀ ', hint: '\\map', title: 'Map type K ⇀ V (`\\map `)' },
  { sym: '∅', insert: '∅', hint: '\\0', title: 'Empty map literal (`\\0 `)' },
  { sym: '┄', insert: '┄ ', hint: '//', title: 'Rails comment (`// `)' },
];

const SCAFFOLD_SNIPPETS: ReadonlyArray<{ label: string; snippet: string; title: string }> = [
  {
    label: '+ Control',
    snippet:
      'pub control ${1:compute}(${2:x}: ${3:u32})\n    ⊢ ${2:x} ≤ 1000\n    ■ ${4:ok} {${5:result}: ${3:u32}}\n│ ■ ${4:ok} {${2:x}}\n╵\n',
    title: 'Insert a control declaration with precondition and Rails body',
  },
  {
    label: '+ Loop (↻)',
    snippet:
      '↻ ${1:step}(${2:i}: ${3:u32} := ${4:0})\n│ ║ ⊢ ${2:i} ≤ ${5:n}\n│ ║ ? ${2:i} = ${5:n} → □\n│ ║ ↑ ${1:step}(${2:i} + 1)',
    title: 'Insert a bounded loop with ║ double rail and ⊢ invariant',
  },
  {
    label: '+ Boundary',
    snippet:
      'supervise\n│ ┆ ${1:work()}\n╞═ fault {${2:message}}\n│ ┆ ■ ${3:failed}',
    title: 'Insert a lexical fault-supervision boundary',
  },
  {
    label: '+ Tasks',
    snippet:
      '~${1:pool}: tasks<${2:worker}> := tasks()\n│ spawn ${2:worker}(${3:arg}) into ${1:pool}\n│ ↻ drain\n│ ║ Δ await next ${1:pool}: ${4:done} {${5:val}} │ empty → □\n│ ║ ↑ drain',
    title: 'Insert a structured concurrency task-set spawn & drain loop',
  },
  {
    label: '+ //! run',
    snippet: '//! run ${1:entry}(${2:arg}) => done ${3:ok}',
    title: 'Insert a repeatable //! run test scenario directive',
  },
];

function renderAssistStrip(): void {
  const glyphHost = $('glyphChipList');
  glyphHost.innerHTML = GLYPH_CHIPS.map(
    (g, idx) =>
      `<button type="button" class="glyph-chip" data-gidx="${idx}" title="${escHtml(g.title)}"><span class="g-sym">${escHtml(g.sym)}</span><span class="g-hint">${escHtml(g.hint)}</span></button>`,
  ).join('');

  glyphHost.addEventListener('mousedown', (e) => {
    if ((e.target as HTMLElement).closest('button')) e.preventDefault();
  });
  glyphHost.addEventListener('click', (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-gidx]');
    if (!btn) return;
    const item = GLYPH_CHIPS[Number(btn.dataset.gidx)];
    if (!item) return;
    editor.trigger('assist', 'type', { text: item.insert });
    editor.focus();
  });

  const scaffoldHost = $('scaffoldChipList');
  scaffoldHost.innerHTML = SCAFFOLD_SNIPPETS.map(
    (s, idx) =>
      `<button type="button" class="glyph-chip" data-sidx="${idx}" title="${escHtml(s.title)}"><span class="g-sym">${escHtml(s.label)}</span></button>`,
  ).join('');

  scaffoldHost.addEventListener('mousedown', (e) => {
    if ((e.target as HTMLElement).closest('button')) e.preventDefault();
  });
  scaffoldHost.addEventListener('click', (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-sidx]');
    if (!btn) return;
    const item = SCAFFOLD_SNIPPETS[Number(btn.dataset.sidx)];
    if (!item) return;
    const contrib = editor.getContribution('snippetController2') as unknown as {
      insert?: (snippet: string) => void;
    } | null;
    if (contrib?.insert) {
      contrib.insert(item.snippet);
    } else {
      const plain = item.snippet.replace(/\$\{\d+:([^}]+)\}/g, '$1');
      editor.trigger('assist', 'type', { text: plain });
    }
    editor.focus();
  });
}

// ---------------------------------------------------------------------------
// Preferences Application (Font, Line Height, Theme, Auto-Glyphs)
// ---------------------------------------------------------------------------

function fontFamilyCss(): string {
  return prefs.font === 'juliamono'
    ? "'VN JuliaMono', Menlo, monospace"
    : "'VN DejaVu', 'DejaVu Sans Mono', Menlo, monospace";
}

function renderThemeMenu(): void {
  const menu = $('themeMenu');
  const activeTheme = resolveHalcyonTheme(prefs.theme);
  const groups: HalcyonThemeGroup[] = [
    'DARK FIELD',
    'TERMINAL STUDIES',
    'LIGHT FIELD',
    'HALCYON LEGACY',
  ];

  let html = `<div class="theme-menu-heading"><span>DISPLAY THEME</span><span>${HALCYON_THEMES.length}</span></div>`;
  for (const grp of groups) {
    const items = HALCYON_THEMES.filter((t) => t.group === grp);
    if (items.length === 0) continue;
    html += `<div class="theme-group-label">${escHtml(grp)}</div>`;
    for (const t of items) {
      const checked = t.id === activeTheme.id;
      const pvStyle = `--pv-bg:${t.desktop};--pv-pane:${t.open};--pv-rule:${t.structure};--pv-signal:${t.amber};`;
      html += `<button type="button" class="theme-option" role="menuitemradio" aria-checked="${checked}" data-theme-id="${escHtml(t.id)}">
        <span class="theme-preview" style="${pvStyle}" aria-hidden="true"><i></i><i></i><i></i></span>
        <span class="theme-option-copy"><strong>${escHtml(t.name)}</strong><small>${escHtml(t.tagline)}</small></span>
        <b aria-hidden="true">✓</b>
      </button>`;
    }
  }
  menu.innerHTML = html;
}

function selectHalcyonTheme(themeId: string): void {
  const resolved = resolveHalcyonTheme(themeId);
  prefs.theme = resolved.id;
  if (resolved.light) {
    prefs.lastLightTheme = resolved.id;
  } else {
    prefs.lastDarkTheme = resolved.id;
  }
  savePrefs();
  applyPreferences();
}

function applyPreferences(): void {
  const activeTheme = resolveHalcyonTheme(prefs.theme);
  prefs.theme = activeTheme.id;
  applyHalcyonCssTokens(activeTheme);
  document.documentElement.style.setProperty('--code-font', fontFamilyCss());

  const metaTheme = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  if (metaTheme) metaTheme.content = activeTheme.desktop;

  $('currentThemeName').textContent = activeTheme.name;
  renderThemeMenu();

  $('assistBar').hidden = !prefs.showAssist;
  $('btnToggleAssist').setAttribute('aria-pressed', String(prefs.showAssist));

  $('toggleAutoGlyphs').textContent = `AUTO-GLYPHS: ${prefs.autoGlyphs ? 'ON' : 'OFF'}`;
  $('toggleFont').textContent =
    prefs.font === 'juliamono' ? 'FONT: JULIAMONO' : 'FONT: DEJAVU';
  $('toggleLineHeight').textContent = prefs.joinedRails ? 'RAILS: JOINED' : 'RAILS: RELAXED';
  $('toggleTheme').textContent = `THEME: ${activeTheme.name.toUpperCase()}`;

  if (editor) {
    monaco.editor.setTheme(monacoThemeNameFor(activeTheme.id));
    editor.updateOptions({
      fontFamily: fontFamilyCss(),
      lineHeight: prefs.joinedRails ? 16 : 20,
    });
    if (document.fonts?.ready) {
      void document.fonts.ready.then(() => monaco.editor.remeasureFonts());
    }
  }
}

// ---------------------------------------------------------------------------
// Tab Management & Workspace VFS
// ---------------------------------------------------------------------------

function getActiveTab(): WorkspaceTab | undefined {
  return tabs.find((t) => t.id === activeTabId);
}

function syncActiveTabContent(): void {
  const active = getActiveTab();
  if (active && editor) {
    active.content = editor.getValue();
  }
}

function buildWorkspaceVfs(): Record<string, string> {
  syncActiveTabContent();
  const files: Record<string, string> = {};
  for (const t of tabs) {
    files[t.name] = t.content;
  }
  return files;
}

function saveTabsToStorage(): void {
  syncActiveTabContent();
  const persisted = tabs.filter((t) => !t.isPreview);
  const active = getActiveTab();
  const savedActiveName =
    active && !active.isPreview
      ? active.name
      : persisted[persisted.length - 1]?.name ?? '';
  try {
    localStorage.setItem(
      TABS_STORAGE_KEY,
      JSON.stringify({
        tabs: persisted.map((t) => ({ name: t.name, content: t.content, modified: t.modified })),
        activeName: savedActiveName,
      }),
    );
  } catch {
    // ignore storage quota errors
  }
}

function renderTabs(): void {
  const host = $('tabList');
  host.innerHTML = tabs
    .map((t) => {
      const classes = ['tab-item'];
      if (t.id === activeTabId) classes.push('active');
      if (t.isPreview) classes.push('preview');
      return `<div class="${classes.join(' ')}" data-tid="${t.id}" role="tab" aria-selected="${t.id === activeTabId}" title="${t.isPreview ? 'Preview tab (double-click to pin or rename)' : 'Double-click to rename'}">
        <span class="tab-label">${escHtml(t.name)}</span>
        ${t.modified ? '<span class="tab-dirty">●</span>' : ''}
        <button type="button" class="tab-close" data-close="${t.id}" title="Close tab">×</button>
      </div>`;
    })
    .join('');

  const active = getActiveTab();
  if (active) {
    $('activeFileName').textContent = active.name;
    $('activeFileDirty').hidden = !active.modified;
  }
}

function switchToTab(id: string): void {
  if (id === activeTabId && editor.getValue() === getActiveTab()?.content) {
    renderTabs();
    return;
  }
  syncActiveTabContent();
  const next = tabs.find((t) => t.id === id);
  if (!next) return;
  activeTabId = next.id;
  lastRevert = null;

  isProgrammaticEdit = true;
  editor.setValue(next.content);
  editor.setScrollTop(0);
  isProgrammaticEdit = false;

  renderTabs();
  saveTabsToStorage();
  resetInteractiveState();
  schedulePipeline(true);
}

function uniqueTabName(base = 'untitled.rails'): string {
  if (!tabs.some((t) => t.name === base)) return base;
  const dot = base.lastIndexOf('.');
  const stem = dot > 0 ? base.slice(0, dot) : base;
  const ext = dot > 0 ? base.slice(dot) : '.rails';
  let k = 2;
  while (tabs.some((t) => t.name === `${stem}_${k}${ext}`)) k++;
  return `${stem}_${k}${ext}`;
}

function createOrFocusTab(name: string, content: string, isPreview = false): WorkspaceTab {
  syncActiveTabContent();

  if (!isPreview) {
    const existing = tabs.find((t) => t.name === name && !t.isPreview);
    if (existing) {
      existing.content = content;
      switchToTab(existing.id);
      return existing;
    }
  }

  if (isPreview) {
    const prevIdx = tabs.findIndex((t) => t.isPreview);
    if (prevIdx >= 0) {
      const reused = tabs[prevIdx];
      reused.name = name;
      reused.content = content;
      reused.modified = false;
      activeTabId = '';
      switchToTab(reused.id);
      return reused;
    }
  }

  const tab: WorkspaceTab = {
    id: `t${tabSeq++}`,
    name: isPreview ? name : uniqueTabName(name),
    content,
    modified: false,
    isPreview,
  };
  tabs.push(tab);
  switchToTab(tab.id);
  return tab;
}

function closeTab(id: string): void {
  const idx = tabs.findIndex((t) => t.id === id);
  if (idx < 0) return;
  tabs.splice(idx, 1);
  if (tabs.length === 0) {
    createOrFocusTab('welcome.rails', WELCOME_SHOWOFF_RAILS, false);
    return;
  }
  if (activeTabId === id) {
    const neighbor = tabs[Math.min(idx, tabs.length - 1)];
    activeTabId = '';
    switchToTab(neighbor.id);
  } else {
    renderTabs();
    saveTabsToStorage();
    schedulePipeline(false);
  }
}

async function restoreInitialTabs(): Promise<void> {
  // 1. Check URL `#vn2=...` shared workspace first!
  if (window.location.hash.length > 5) {
    const shared = await decodeWorkspaceHash(window.location.hash);
    if (shared && shared.tabs.length > 0) {
      tabs = shared.tabs.map((t) => ({
        id: `t${tabSeq++}`,
        name: t.name,
        content: t.content,
        modified: false,
        isPreview: false,
      }));
      const target = tabs.find((t) => t.name === shared.active) ?? tabs[0];
      switchToTab(target.id);
      toast('Loaded shared workspace from URL');
      return;
    }
  }

  // 2. Otherwise check `localStorage`
  try {
    const raw = localStorage.getItem(TABS_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as {
        tabs?: Array<{ name: string; content: string; modified?: boolean }>;
        activeName?: string;
      };
      if (parsed.tabs && parsed.tabs.length > 0) {
        tabs = parsed.tabs.map((t) => ({
          id: `t${tabSeq++}`,
          name: t.name,
          content: t.content,
          modified: Boolean(t.modified),
          isPreview: false,
        }));
        const target = tabs.find((t) => t.name === parsed.activeName) ?? tabs[0];
        switchToTab(target.id);
        return;
      }
    }
  } catch {
    // ignore corrupt storage
  }

  // 3. First-time visitor: open the `welcome.rails` show-off starter tab!
  createOrFocusTab('welcome.rails', WELCOME_SHOWOFF_RAILS, false);
}

// ---------------------------------------------------------------------------
// Monaco Editor Creation & Smart Rails Keybindings
// ---------------------------------------------------------------------------

function applySmartEditInMonaco(plan: SmartEditPlan): void {
  const model = editor.getModel();
  if (!model) return;
  isProgrammaticEdit = true;
  try {
    if (plan.undoStopBefore) {
      editor.pushUndoStop();
      editor.executeEdits(
        'smart-rails-fallback',
        plan.undoStopBefore.edits.map((e) => ({
          range: new monaco.Range(e.startLine, e.startCol, e.endLine, e.endCol),
          text: e.text,
          forceMoveMarkers: true,
        })),
      );
      editor.pushUndoStop();
    }
    editor.executeEdits(
      'smart-rails',
      plan.edits.map((e) => ({
        range: new monaco.Range(e.startLine, e.startCol, e.endLine, e.endCol),
        text: e.text,
        forceMoveMarkers: true,
      })),
    );
    editor.setPosition({ lineNumber: plan.cursorLine, column: plan.cursorCol });
    editor.revealPositionInCenterIfOutsideViewport({
      lineNumber: plan.cursorLine,
      column: plan.cursorCol,
    });
  } finally {
    isProgrammaticEdit = false;
  }
}

function createMonacoEditor(): void {
  editor = monaco.editor.create($('monacoHost'), {
    value: '',
    language: LANGUAGE_ID,
    theme: monacoThemeNameFor(prefs.theme),
    automaticLayout: true,
    fontFamily: fontFamilyCss(),
    fontSize: 13.5,
    lineHeight: prefs.joinedRails ? 16 : 20,
    fontLigatures: false,
    letterSpacing: 0,
    minimap: { enabled: false },
    scrollBeyondLastLine: false,
    wordWrap: 'off',
    tabSize: 2,
    insertSpaces: true,
    autoIndent: 'none',
    rulers: [100],
    glyphMargin: true,
    lineNumbersMinChars: 3,
    lineDecorationsWidth: 8,
    unicodeHighlight: {
      ambiguousCharacters: false,
      invisibleCharacters: false,
      nonBasicASCII: false,
    },
    padding: { top: 10, bottom: 14 },
  });

  decorationCollection = editor.createDecorationsCollection();
  stepLineCollection = editor.createDecorationsCollection();

  // Status bar cursor tracking
  editor.onDidChangeCursorPosition((e) => {
    $('statusCursor').textContent = `LN ${e.position.lineNumber}, COL ${e.position.column}`;
  });

  // Intercept Enter, Shift+Tab, Shift+Backspace, Backspace, and `[` for Smart Rails & glyph revert
  editor.onKeyDown((e) => {
    const model = editor.getModel();
    const sel = editor.getSelection();
    if (!model || !sel || !sel.isEmpty()) return;

    // Preserve Monaco's suggest widget Enter/Tab when completion menu is visible (public DOM check)
    const suggestOpen = Boolean(
      editor.getDomNode()?.querySelector('.suggest-widget.visible'),
    );
    if (suggestOpen && (e.keyCode === monaco.KeyCode.Enter || e.keyCode === monaco.KeyCode.Tab)) {
      return;
    }

    const pos = sel.getPosition();

    // 1. Enter -> Smart Rails structural continuation / block step / Δ contract expansion
    if (
      e.keyCode === monaco.KeyCode.Enter &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey &&
      !e.shiftKey
    ) {
      const lines = model.getLinesContent();
      const plan = computeEnterAction(lines, pos.lineNumber, pos.column, knownControls);
      if (plan) {
        e.preventDefault();
        e.stopPropagation();
        lastRevert = null;
        applySmartEditInMonaco(plan);
      }
      return;
    }

    // 2. Shift+Tab or Shift+Backspace -> explicit outdent / pop one rail level (or close body with `╵`)
    if (
      ((e.keyCode === monaco.KeyCode.Tab || e.keyCode === monaco.KeyCode.Backspace) &&
        e.shiftKey &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey)
    ) {
      const plan = computeOutdentRail(model.getLinesContent(), pos.lineNumber, pos.column);
      if (plan) {
        e.preventDefault();
        e.stopPropagation();
        lastRevert = null;
        applySmartEditInMonaco(plan);
      }
      return;
    }

    // 3. `[` on empty `│ ` / `│ ║ ` -> morph into `╞═ ` / `│ ╠═ `
    if (
      e.browserEvent.key === '[' &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey
    ) {
      const line = model.getLineContent(pos.lineNumber);
      const morph = computeOpenBracketMorph(line, pos.lineNumber, pos.column);
      if (morph) {
        e.preventDefault();
        e.stopPropagation();
        lastRevert = null;
        applySmartEditInMonaco(morph);
      }
      return;
    }

    // 4. Plain Backspace -> (a) revert most recent [G8] auto-glyph, OR (b) join line preserving rail continuity
    if (
      e.keyCode === monaco.KeyCode.Backspace &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey &&
      !e.shiftKey
    ) {
      if (
        lastRevert &&
        lastRevert.lineNumber === pos.lineNumber &&
        lastRevert.endColAfterReplace === pos.column
      ) {
        e.preventDefault();
        e.stopPropagation();
        const rev = lastRevert;
        lastRevert = null;
        isProgrammaticEdit = true;
        editor.executeEdits('glyph-revert', [
          {
            range: new monaco.Range(
              rev.lineNumber,
              rev.startCol,
              rev.lineNumber,
              rev.endColAfterReplace,
            ),
            text: rev.originalAscii,
            forceMoveMarkers: true,
          },
        ]);
        const newCol = rev.startCol + rev.originalAscii.length;
        editor.setPosition({ lineNumber: rev.lineNumber, column: newCol });
        isProgrammaticEdit = false;
        return;
      }

      const joined = computePlainBackspace(
        model.getLinesContent(),
        pos.lineNumber,
        pos.column,
      );
      if (joined) {
        e.preventDefault();
        e.stopPropagation();
        lastRevert = null;
        applySmartEditInMonaco(joined);
      }
    }
  });

  // Multi-line paste rail prefixing
  editor.getDomNode()?.addEventListener(
    'paste',
    (ev: ClipboardEvent) => {
      const model = editor.getModel();
      const sel = editor.getSelection();
      if (!model || !sel || !sel.isEmpty()) return;
      const text = ev.clipboardData?.getData('text/plain') ?? '';
      if (!text.includes('\n')) return;
      const pos = sel.getPosition();
      const currentLine = model.getLineContent(pos.lineNumber);
      const prefixed = formatPastedTextForRail(currentLine, pos.column, text);
      if (prefixed) {
        ev.preventDefault();
        ev.stopPropagation();
        isProgrammaticEdit = true;
        editor.pushUndoStop();
        editor.executeEdits('smart-paste', [
          {
            range: sel,
            text: prefixed,
            forceMoveMarkers: true,
          },
        ]);
        editor.pushUndoStop();
        isProgrammaticEdit = false;
      }
    },
    true,
  );

  // Content change listener -> live [G8] auto-transliteration + debounced WASM pipeline
  editor.onDidChangeModelContent((event) => {
    const active = getActiveTab();
    if (active && !isProgrammaticEdit) {
      if (active.isPreview) {
        active.isPreview = false;
      }
      active.modified = true;
      active.content = editor.getValue();
      renderTabs();
      saveTabsToStorage();
    }

    if (
      !isProgrammaticEdit &&
      prefs.autoGlyphs &&
      !event.isUndoing &&
      !event.isRedoing &&
      event.changes.length === 1
    ) {
      const change = event.changes[0];
      // Only trigger auto-transliteration on single-character typing (never bulk paste)
      if (change.text.length === 1 && change.text !== '\n' && change.rangeLength === 0) {
        const model = editor.getModel();
        if (model) {
          const lineNo = change.range.startLineNumber;
          const cursorCol = change.range.startColumn + 1;
          const line = model.getLineContent(lineNo);
          const match = matchAutoTransliteration(line, cursorCol);
          if (match) {
            isProgrammaticEdit = true;
            editor.pushUndoStop();
            editor.executeEdits('auto-glyph', [
              {
                range: new monaco.Range(lineNo, match.startCol, lineNo, match.endCol),
                text: match.replacement,
                forceMoveMarkers: true,
              },
            ]);
            const endColAfter = match.startCol + match.replacement.length;
            editor.setPosition({ lineNumber: lineNo, column: endColAfter });
            isProgrammaticEdit = false;
            lastRevert = {
              lineNumber: lineNo,
              startCol: match.startCol,
              endColAfterReplace: endColAfter,
              originalAscii: match.originalAscii,
            };
            if (active) {
              active.content = editor.getValue();
              saveTabsToStorage();
            }
          } else {
            lastRevert = null;
          }
        }
      } else {
        lastRevert = null;
      }
    }

    schedulePipeline(false);
  });

  // Editor keyboard shortcuts
  editor.addAction({
    id: 'vn2.formatRails',
    label: 'Format into Canonical Rails [G10]',
    keybindings: [monaco.KeyMod.Shift | monaco.KeyMod.Alt | monaco.KeyCode.KeyF],
    run: () => void runFormat(),
  });
  editor.addAction({
    id: 'vn2.checkAndRun',
    label: 'Check Proofs & Run Scenarios',
    keybindings: [monaco.KeyMod.CtrlCmd | monaco.KeyCode.Enter],
    run: () => void runCheckAndBatch(),
  });
}

// ---------------------------------------------------------------------------
// Two-Stage WASM Compiler Pipeline & Editor Decorations
// ---------------------------------------------------------------------------

function schedulePipeline(immediate: boolean): void {
  if (analyzeTimer !== null) window.clearTimeout(analyzeTimer);
  if (checkTimer !== null) window.clearTimeout(checkTimer);

  client.cancelInFlightChecks();
  const myEpoch = ++analysisEpoch;

  analyzeTimer = window.setTimeout(
    async () => {
      const active = getActiveTab();
      if (!active) return;
      const files = buildWorkspaceVfs();
      try {
        const res = await client.analyze(active.name, files);
        if (myEpoch !== analysisEpoch) return;
        lastAnalyze = res;
        knownControls = res.controls ?? [];
        updateInteractiveControlsList();
        renderBatchPlaceholder(res);

        if (!res.ok) {
          lastCheck = null;
          applyEditorMarkersAndGutter(res.errors, res.warnings ?? [], []);
          renderProofsPane();
          return;
        }
        // Clear syntax errors immediately while Phase 3 proof check runs
        applyEditorMarkersAndGutter([], res.warnings ?? [], lastCheck?.proved ?? []);

        checkTimer = window.setTimeout(
          async () => {
            try {
              const chk = await client.check(active.name, files, {
                includeCertificates: true,
                tickLimit: 700,
              });
              if (myEpoch !== analysisEpoch) return;
              lastCheck = chk;
              applyEditorMarkersAndGutter(chk.errors, chk.warnings, chk.proved);
              renderProofsPane();
              if (activeInspectorTab === 'ir') {
                void refreshIrPane();
              }
            } catch (err) {
              if (err instanceof Error && err.message === 'CANCELLED') return;
            }
          },
          immediate ? 20 : 340,
        );
      } catch (err) {
        if (err instanceof Error && err.message === 'CANCELLED') return;
      }
    },
    immediate ? 10 : 120,
  );
}

function applyEditorMarkersAndGutter(
  errors: CompilerError[],
  warnings: CompilerWarning[],
  proved: CheckResponse['proved'],
): void {
  const model = editor.getModel();
  const active = getActiveTab();
  if (!model || !active) return;

  const markers: monaco.editor.IMarkerData[] = [];
  const decorations: monaco.editor.IModelDeltaDecoration[] = [];
  const errorLines = new Set<number>();

  for (const err of errors) {
    if (err.file && err.file !== active.name) continue;
    const ln = Math.min(Math.max(1, err.line), model.getLineCount());
    errorLines.add(ln);
    const cexText = err.counterexample ? `\nCounterexample: ${err.counterexample}` : '';
    markers.push({
      severity: monaco.MarkerSeverity.Error,
      startLineNumber: ln,
      startColumn: 1,
      endLineNumber: ln,
      endColumn: model.getLineMaxColumn(ln),
      message: `${err.message} [${err.clause}]${cexText}`,
    });
    decorations.push({
      range: new monaco.Range(ln, 1, ln, 1),
      options: {
        isWholeLine: false,
        glyphMarginClassName: 'vn-gutter-error',
        glyphMarginHoverMessage: {
          value: `**[${err.clause}]** ${err.message}${err.counterexample ? `\n\n\`${err.counterexample}\`` : ''}`,
        },
      },
    });
  }

  for (const w of warnings) {
    const ln = Math.min(Math.max(1, w.line), model.getLineCount());
    markers.push({
      severity: monaco.MarkerSeverity.Warning,
      startLineNumber: ln,
      startColumn: 1,
      endLineNumber: ln,
      endColumn: model.getLineMaxColumn(ln),
      message: `${w.message} [${w.clause}]`,
    });
  }

  // Group proved obligations by line for clean ✓ gutter hover
  const provedByLine = new Map<number, string[]>();
  for (const p of proved) {
    if (errorLines.has(p.line)) continue;
    if (p.line < 1 || p.line > model.getLineCount()) continue;
    const list = provedByLine.get(p.line) ?? [];
    list.push(`\`[${p.clause}]\` in \`${p.control}\``);
    provedByLine.set(p.line, list);
  }
  for (const [ln, items] of provedByLine) {
    decorations.push({
      range: new monaco.Range(ln, 1, ln, 1),
      options: {
        isWholeLine: false,
        glyphMarginClassName: 'vn-gutter-proved',
        glyphMarginHoverMessage: {
          value: `**Proved (${items.length} obligation${items.length > 1 ? 's' : ''})** — validated by kernel:\n- ${items.join('\n- ')}`,
        },
      },
    });
  }

  monaco.editor.setModelMarkers(model, LANGUAGE_ID, markers);
  decorationCollection.set(decorations);

  // Update Proofs tab badge
  const badge = $('badgeProofs');
  if (errors.length > 0) {
    badge.hidden = false;
    badge.className = 'insp-badge err';
    badge.textContent = `${errors.length} ✗`;
  } else if (proved.length > 0) {
    badge.hidden = false;
    badge.className = 'insp-badge ok';
    badge.textContent = `${proved.length} ✓`;
  } else {
    badge.hidden = true;
  }
}

function jumpToLine(line: number, file?: string | null): void {
  if (file) {
    const targetTab = tabs.find((t) => t.name === file || file.endsWith(`/${t.name}`));
    if (targetTab && targetTab.id !== activeTabId) {
      switchToTab(targetTab.id);
    }
  }
  const model = editor.getModel();
  if (!model) return;
  const ln = Math.min(Math.max(1, line), model.getLineCount());
  editor.revealLineInCenter(ln);
  editor.setPosition({ lineNumber: ln, column: 1 });
  editor.focus();
}

// ---------------------------------------------------------------------------
// Format (`[G10]`) & Check+Run Actions
// ---------------------------------------------------------------------------

async function runFormat(): Promise<void> {
  const active = getActiveTab();
  if (!active) return;
  const src = editor.getValue();
  const res = await client.format(active.name, buildWorkspaceVfs());
  if (!res.ok || res.formatted === undefined) {
    const loc = res.file ? `${res.file}:${res.line ?? '?'}` : `line ${res.line ?? '?'}`;
    toast(`Format refused at ${loc}: ${res.error ?? 'syntax error'} [${res.clause ?? ''}]`, 4000);
    if (res.line) jumpToLine(res.line, res.file ?? null);
    return;
  }
  if (res.formatted === src) {
    toast('Already in canonical [G10] Rails form');
    return;
  }
  const model = editor.getModel();
  if (!model) return;
  const pos = editor.getPosition();
  isProgrammaticEdit = true;
  editor.pushUndoStop();
  editor.executeEdits('vn2-format', [
    {
      range: model.getFullModelRange(),
      text: res.formatted,
      forceMoveMarkers: true,
    },
  ]);
  editor.pushUndoStop();
  isProgrammaticEdit = false;
  if (pos) {
    editor.setPosition({
      lineNumber: Math.min(pos.lineNumber, model.getLineCount()),
      column: pos.column,
    });
  }
  active.content = res.formatted;
  active.modified = true;
  renderTabs();
  saveTabsToStorage();
  toast('Formatted into canonical 100-col Rails [G10]');
  schedulePipeline(true);
}

async function runCheckAndBatch(): Promise<void> {
  const active = getActiveTab();
  if (!active) return;
  const files = buildWorkspaceVfs();
  const chk = await client.check(active.name, files, { includeCertificates: true, tickLimit: 1200 });
  lastCheck = chk;
  applyEditorMarkersAndGutter(chk.errors, chk.warnings, chk.proved);
  renderProofsPane();

  if (!chk.ok) {
    switchInspectorTab('proofs');
    toast(`Refused: ${chk.errors.length} error(s)`);
    return;
  }

  const batch = await client.runDirectives(active.name, files);
  renderBatchResults(batch);
  if (batch.totalRuns > 0) {
    switchInspectorTab('run');
    toast(`Checked (${chk.certificateCount} certs) · ${batch.passedRuns}/${batch.totalRuns} scenarios passed`);
  } else {
    switchInspectorTab('run');
    toast(`Checked (${chk.certificateCount} certs) — ready for Interactive Stepper`);
  }
}

// ---------------------------------------------------------------------------
// Inspector Tab 1: Batch `//! run` & Interactive Host Stepper
// ---------------------------------------------------------------------------

function renderBatchPlaceholder(analyzed: AnalyzeResponse): void {
  const runs = (analyzed.directives ?? []).filter((d) => d.kind === 'run');
  const card = $('batchDirectivesCard');
  if (runs.length === 0) {
    card.hidden = true;
    $('badgeRun').hidden = true;
    return;
  }
  card.hidden = false;
  $('batchSubtext').textContent = `${runs.length} scenario${runs.length > 1 ? 's' : ''} in file — click Run All (⌃↵) to verify Oracle + Erased`;
  if ($('batchResultsList').children.length === 0) {
    $('batchResultsList').innerHTML = runs
      .map(
        (r) => `<div class="scenario-item">
          <div class="scenario-top" data-line="${r.line}">
            <span class="pill parity">L${r.line}</span>
            <span class="scenario-code">${escHtml(r.summary)}</span>
          </div>
        </div>`,
      )
      .join('');
    bindLineClicks($('batchResultsList'));
  }
}

function renderBatchResults(res: RunDirectivesResponse): void {
  const card = $('batchDirectivesCard');
  if (res.totalRuns === 0 && (res.overallFailures?.length ?? 0) === 0) {
    card.hidden = true;
    return;
  }
  card.hidden = false;
  $('batchSubtext').textContent = `${res.passedRuns} / ${res.totalRuns} scenarios passed in Oracle + Erased`;

  const badge = $('badgeRun');
  badge.hidden = false;
  badge.className = res.ok ? 'insp-badge ok' : 'insp-badge err';
  badge.textContent = `${res.passedRuns}/${res.totalRuns}`;

  const list = $('batchResultsList');
  list.innerHTML = res.scenarios
    .map((s) => {
      const ruleCount = Object.values(s.rules).reduce((a, b) => a + b, 0);
      return `<div class="scenario-item">
        <div class="scenario-top" data-line="${s.line}">
          <span class="pill ${s.passed ? 'pass' : 'fail'}">${s.passed ? 'PASS' : 'FAIL'}</span>
          ${s.compared ? '<span class="pill parity" title="Oracle and Erased interpreters agreed">Oracle = Erased</span>' : ''}
          <span style="color:var(--muted);font-size:11px">L${s.line} · ${ruleCount} rule steps</span>
        </div>
        <div class="scenario-code">${escHtml(s.summary)}</div>
        ${s.failures.map((f) => `<div class="scenario-fail-msg">${escHtml(f)}</div>`).join('')}
      </div>`;
    })
    .join('');

  if (res.overallFailures && res.overallFailures.length > 0 && res.scenarios.length === 0) {
    list.innerHTML = res.overallFailures
      .map((f) => `<div class="scenario-item"><div class="scenario-fail-msg">${escHtml(f)}</div></div>`)
      .join('');
  }
  bindLineClicks(list);
}

function bindLineClicks(container: HTMLElement): void {
  container.querySelectorAll<HTMLElement>('[data-line]').forEach((el) => {
    el.addEventListener('click', () => {
      const ln = Number(el.dataset.line);
      if (ln > 0) jumpToLine(ln, el.dataset.file || null);
    });
  });
}

function updateInteractiveControlsList(): void {
  const runnable = knownControls.filter((c) => !c.isExtern);
  const sel = $<HTMLSelectElement>('selectControl');
  const prev = sel.value || interactiveEntryName;

  if (runnable.length === 0) {
    sel.innerHTML = '<option value="">(no defined controls)</option>';
    $('entryParamsForm').innerHTML = '';
    return;
  }

  sel.innerHTML = runnable
    .map((c) => {
      const sig = c.parameters.map((p) => `${p.name}: ${p.ty}`).join(', ');
      return `<option value="${escHtml(c.name)}">${escHtml(c.name)}(${escHtml(sig)})</option>`;
    })
    .join('');

  const chosen = runnable.find((c) => c.name === prev) ?? runnable[0];
  sel.value = chosen.name;
  if (interactiveEntryName !== chosen.name) {
    interactiveEntryName = chosen.name;
    renderEntryParamsForm(chosen);
  }
}

function renderEntryParamsForm(ctrl: ControlInfo): void {
  const host = $('entryParamsForm');
  if (ctrl.parameters.length === 0) {
    host.innerHTML = '<div class="card-sub">Takes 0 arguments — click Start below.</div>';
    return;
  }
  host.innerHTML = ctrl.parameters
    .map((p) => {
      const key = `${ctrl.name}:${p.name}`;
      let def = interactiveArgValues[key];
      if (def === undefined) {
        // Smart human-friendly defaults for common parameter names
        if (p.ty.includes('string') && p.name.includes('path')) def = '"notes.txt"';
        else if (p.ty.includes('string') && p.name.includes('endpoint')) def = '"vault.local"';
        else if (p.ty.includes('string') && p.name.includes('key')) def = '"api_key"';
        else if (p.ty.includes('string')) def = '"hello"';
        else if (p.name.includes('tries') || p.name.includes('attempts')) def = '3';
        else if (p.name === 'total') def = '10';
        else if (p.name === 'used') def = '4';
        else def = p.defaultValue;
        interactiveArgValues[key] = def;
      }
      return `<div class="field-row">
        <label title="${escHtml(p.ty)}">${escHtml(p.name)}: <span style="opacity:0.7">${escHtml(p.ty)}</span></label>
        <input type="text" data-param="${escHtml(p.name)}" value="${escHtml(def)}" spellcheck="false" />
      </div>`;
    })
    .join('');

  host.querySelectorAll<HTMLInputElement>('input[data-param]').forEach((inp) => {
    inp.addEventListener('input', () => {
      interactiveArgValues[`${ctrl.name}:${inp.dataset.param!}`] = inp.value;
    });
  });
}

function resetInteractiveState(): void {
  interactiveSteps = [];
  stepLineCollection?.set([]);
  $('interactiveStage').innerHTML = '';
}

function highlightExternCallInEditor(controlName: string): void {
  const model = editor.getModel();
  if (!model) return;
  const lines = model.getLinesContent();
  const short = controlName.includes('__') ? controlName.split('__').pop()! : controlName;
  const re = new RegExp(`\\b${short.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\(`);
  for (let i = 0; i < lines.length; i++) {
    const ln = lines[i];
    if (ln.trimStart().startsWith('extern ') || ln.trimStart().startsWith('//!')) continue;
    if (re.test(ln)) {
      stepLineCollection.set([
        {
          range: new monaco.Range(i + 1, 1, i + 1, 1),
          options: { isWholeLine: true, className: 'vn-line-stepping' },
        },
      ]);
      editor.revealLineInCenterIfOutsideViewport(i + 1);
      return;
    }
  }
  stepLineCollection.set([]);
}

async function executeInteractiveStep(): Promise<void> {
  const active = getActiveTab();
  const selName = $<HTMLSelectElement>('selectControl').value;
  const ctrl = knownControls.find((c) => c.name === selName && !c.isExtern);
  if (!active || !ctrl) {
    toast('Select a defined control to run');
    return;
  }

  const args = ctrl.parameters.map(
    (p) => interactiveArgValues[`${ctrl.name}:${p.name}`] ?? p.defaultValue,
  );
  const res = await client.stepInteractive({
    entryFile: active.name,
    files: buildWorkspaceVfs(),
    entry: ctrl.name,
    args,
    steps: interactiveSteps,
  });

  renderInteractiveStage(res);
}

function renderTimelineHtml(history: StepInteractiveResponse['history']): string {
  if (!history || history.length === 0) return '';
  return `<div class="timeline-box">
    <div class="timeline-title">Decision Timeline (click any step to rewind &amp; branch)</div>
    ${history
      .map(
        (h, idx) => `<div class="timeline-step" data-rewind="${idx}" title="Rewind right before step ${idx + 1} and choose a different host outcome">
          <span><strong>${idx + 1}.</strong> ${escHtml(h.label)} → <code>${escHtml(h.detail)}</code></span>
          <span class="timeline-rewind">↩ Rewind here</span>
        </div>`,
      )
      .join('')}
  </div>`;
}

function renderInteractiveStage(res: StepInteractiveResponse): void {
  const stage = $('interactiveStage');
  if (!res.ok) {
    stepLineCollection.set([]);
    const msg = res.error ?? res.errors?.map((e) => e.message).join('; ') ?? 'Run error';
    stage.innerHTML = `<div class="finish-card stuck"><strong style="color:var(--danger)">Run Error:</strong> <code>${escHtml(msg)}</code></div>`;
    return;
  }

  const timelineHtml = renderTimelineHtml(res.history);

  if (res.status === 'paused' && res.prompt) {
    const p = res.prompt;
    if (p.promptKind === 'call') {
      highlightExternCallInEditor(p.control);
      const writesHtml =
        p.writableParams.length > 0
          ? `<div class="alt-choice-card">
              <div style="font-size:11.5px;color:var(--muted)">Optional <code>&amp;~</code> exclusive borrow writes on return:</div>
              ${p.writableParams
                .map(
                  (w) => `<div class="field-row">
                    <label>~${escHtml(w.name)} (${escHtml(w.ty)})</label>
                    <input type="text" data-write-idx="${w.index}" data-orig="${escHtml(w.currentValue)}" value="${escHtml(w.currentValue)}" />
                  </div>`,
                )
                .join('')}
            </div>`
          : '';

      const altsHtml = p.alternatives
        .map(
          (alt, aIdx) => `<div class="alt-choice-card" data-alt-card="${aIdx}">
            <button type="button" class="alt-btn" data-pick-alt="${escHtml(alt.name)}" data-aidx="${aIdx}">
              ■ ${escHtml(alt.name)}${alt.fields.length ? ` {${alt.fields.map((f) => f.name).join(', ')}}` : ''}
            </button>
            ${alt.fields
              .map(
                (f, fIdx) => `<div class="field-row">
                  <label>${escHtml(f.name)}: ${escHtml(f.ty)}</label>
                  <input type="text" data-fidx="${fIdx}" value="${escHtml(f.defaultValue)}" spellcheck="false" />
                </div>`,
              )
              .join('')}
          </div>`,
        )
        .join('');

      const faultHtml = p.faults
        ? `<div class="field-row">
            <input type="text" id="hostFaultMsg" value="io fault" placeholder="Fault message" />
            <button type="button" class="small-btn warn" id="btnDeliverFault">⚡ Deliver Fault</button>
          </div>`
        : '';

      const cancelHtml = p.canCancelRoot
        ? `<button type="button" class="small-btn warn" id="btnCancelRoot">⚡ Cancel Root Task</button>`
        : '';

      stage.innerHTML = `
        ${timelineHtml}
        <div class="prompt-card">
          <div class="prompt-header">
            <span class="prompt-title">⏸ Waiting on Host: ${escHtml(p.control)}(${escHtml(p.arguments.join(', '))})</span>
            ${cancelHtml}
          </div>
          ${writesHtml}
          ${altsHtml}
          ${faultHtml}
        </div>
      `;

      const collectWrites = (): Array<{ index: number; value: string }> => {
        const out: Array<{ index: number; value: string }> = [];
        stage.querySelectorAll<HTMLInputElement>('input[data-write-idx]').forEach((inp) => {
          if (inp.value.trim() !== '' && inp.value !== inp.dataset.orig) {
            out.push({ index: Number(inp.dataset.writeIdx), value: inp.value.trim() });
          }
        });
        return out;
      };

      stage.querySelectorAll<HTMLButtonElement>('[data-pick-alt]').forEach((btn) => {
        btn.addEventListener('click', () => {
          const altName = btn.dataset.pickAlt!;
          const card = btn.closest<HTMLElement>('[data-alt-card]')!;
          const payload = Array.from(card.querySelectorAll<HTMLInputElement>('input[data-fidx]')).map(
            (i) => i.value.trim(),
          );
          interactiveSteps.push({
            kind: 'call',
            control: p.control,
            completionType: 'returned',
            alternative: altName,
            payload,
            writes: collectWrites(),
          });
          void executeInteractiveStep();
        });
      });

      stage.querySelector('#btnDeliverFault')?.addEventListener('click', () => {
        const msg = ($<HTMLInputElement>('hostFaultMsg')?.value || 'fault').trim();
        interactiveSteps.push({
          kind: 'call',
          control: p.control,
          completionType: 'fault',
          faultMessage: msg,
          writes: collectWrites(),
        });
        void executeInteractiveStep();
      });

      stage.querySelector('#btnCancelRoot')?.addEventListener('click', () => {
        interactiveSteps.push({ kind: 'cancel_root' });
        void executeInteractiveStep();
      });
    } else {
      // PickWaiting prompt (multiple concurrent async tasks awaiting host I/O)
      stage.innerHTML = `
        ${timelineHtml}
        <div class="prompt-card">
          <div class="prompt-header">
            <span class="prompt-title">⏸ Choose Which Concurrent Async Call Wakes First</span>
            ${p.canCancelRoot ? '<button type="button" class="small-btn warn" id="btnCancelRoot">⚡ Cancel Root</button>' : ''}
          </div>
          ${p.options
            .map(
              (o) => `<button type="button" class="alt-btn" data-wake="${o.choice}">
                Task #${o.choice}: ${escHtml(o.control)}(${escHtml(o.arguments.join(', '))})
              </button>`,
            )
            .join('')}
        </div>
      `;
      stage.querySelectorAll<HTMLButtonElement>('[data-wake]').forEach((btn) => {
        btn.addEventListener('click', () => {
          interactiveSteps.push({ kind: 'waiting', choice: Number(btn.dataset.wake) });
          void executeInteractiveStep();
        });
      });
      stage.querySelector('#btnCancelRoot')?.addEventListener('click', () => {
        interactiveSteps.push({ kind: 'cancel_root' });
        void executeInteractiveStep();
      });
    }

    bindRewindClicks(stage);
    return;
  }

  // Finished!
  stepLineCollection.set([]);
  const isBad = res.endKind === 'stuck' || res.endKind === 'violation' || res.parity === 'differ';
  const traceLines = res.trace ?? [];
  const ruleTotal = Object.values(res.rules ?? {}).reduce((a, b) => a + b, 0);

  stage.innerHTML = `
    ${timelineHtml}
    <div class="finish-card ${isBad ? 'stuck' : ''}">
      <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap">
        <strong style="font-family:var(--code-font)">${escHtml(res.oracleEnd ?? '')}</strong>
        <div style="display:flex;gap:6px;align-items:center">
          ${res.parity === 'same' ? '<span class="pill pass">Oracle = Erased</span>' : ''}
          <span style="font-size:11px;color:var(--muted)">${res.stepsExecuted ?? 0} steps · ${ruleTotal} rules</span>
        </div>
      </div>
      ${
        res.stuck
          ? `<div class="scenario-fail-msg" data-line="${res.stuck.line}" style="cursor:pointer">
              Stuck X${res.stuck.state} [${escHtml(res.stuck.clause)}] at ${escHtml(res.stuck.control)}:${res.stuck.line} — ${escHtml(res.stuck.detail)}
            </div>`
          : ''
      }
      ${
        traceLines.length > 0
          ? `<details open><summary style="font-size:11.5px;color:var(--muted);cursor:pointer">Host Trace (${traceLines.length} events)</summary><pre class="code-view" style="margin-top:6px">${escHtml(traceLines.join('\n'))}</pre></details>`
          : '<div style="font-size:11.5px;color:var(--muted)">Pure run — 0 host events emitted.</div>'
      }
      ${
        res.savedDirective
          ? `<button type="button" class="small-btn primary" id="btnSaveDirective">+ Save as <code>//! run</code> Test in Editor</button>`
          : ''
      }
    </div>
  `;

  bindRewindClicks(stage);
  bindLineClicks(stage);

  stage.querySelector('#btnSaveDirective')?.addEventListener('click', () => {
    if (!res.savedDirective) return;
    const model = editor.getModel();
    if (!model) return;
    const current = model.getValue();
    const sep = current.endsWith('\n') ? '' : '\n';
    const nextText = `${current}${sep}${res.savedDirective}\n`;
    isProgrammaticEdit = true;
    editor.pushUndoStop();
    editor.executeEdits('save-directive', [
      { range: model.getFullModelRange(), text: nextText, forceMoveMarkers: true },
    ]);
    editor.pushUndoStop();
    isProgrammaticEdit = false;
    editor.revealLine(model.getLineCount());
    toast('Appended //! run scenario to active tab');
    void runCheckAndBatch();
  });
}

function bindRewindClicks(container: HTMLElement): void {
  container.querySelectorAll<HTMLElement>('[data-rewind]').forEach((el) => {
    el.addEventListener('click', () => {
      const idx = Number(el.dataset.rewind);
      interactiveSteps = interactiveSteps.slice(0, idx);
      void executeInteractiveStep();
    });
  });
}

// ---------------------------------------------------------------------------
// Inspector Tab 2: Proofs, Counterexamples & Certificates
// ---------------------------------------------------------------------------

function renderProofsPane(): void {
  const banner = $('proofSummaryBanner');
  const diagHost = $('diagnosticsList');
  const provedCard = $('provedCard');
  const countsCard = $('countsCard');
  $('revalidateToast').hidden = true;

  const errors = lastCheck?.errors ?? lastAnalyze?.errors ?? [];
  const warnings = lastCheck?.warnings ?? lastAnalyze?.warnings ?? [];

  if (errors.length > 0) {
    banner.className = 'proof-banner err';
    banner.textContent = `✗ Refused — ${errors.length} error${errors.length > 1 ? 's' : ''}${warnings.length ? `, ${warnings.length} warning(s)` : ''}`;
  } else if (lastCheck?.ok) {
    banner.className = 'proof-banner ok';
    banner.textContent = `✓ Accepted — ${lastCheck.certificateCount} proof obligation${lastCheck.certificateCount === 1 ? '' : 's'} verified in independent kernel`;
  } else {
    banner.className = 'proof-banner';
    banner.textContent = 'Checking program…';
  }

  const cardsHtml: string[] = [];
  for (const err of errors) {
    const where = [err.file, err.control, `L${err.line}`].filter(Boolean).join(' · ');
    cardsHtml.push(`<div class="diag-card" data-line="${err.line}" data-file="${escHtml(err.file ?? '')}">
      <div class="diag-head"><span>${escHtml(where)}</span><span>[${escHtml(err.clause)}]</span></div>
      <div>${escHtml(err.message)}</div>
      ${err.counterexample ? `<div class="diag-cex">Counterexample: ${escHtml(err.counterexample)}</div>` : ''}
    </div>`);
  }
  for (const w of warnings) {
    cardsHtml.push(`<div class="diag-card warning" data-line="${w.line}">
      <div class="diag-head"><span>${escHtml(w.control)} · L${w.line}</span><span>warning [${escHtml(w.clause)}]</span></div>
      <div>${escHtml(w.message)}</div>
    </div>`);
  }
  diagHost.innerHTML = cardsHtml.join('');
  bindLineClicks(diagHost);

  if (lastCheck && lastCheck.proved.length > 0) {
    provedCard.hidden = false;
    $('provedCountLabel').textContent = String(lastCheck.certificateCount);
    $('provedList').innerHTML = lastCheck.proved
      .map(
        (p) =>
          `<button type="button" class="proved-chip" data-line="${p.line}" title="Jump to line ${p.line}">✓ ${escHtml(p.control)}:${p.line} [${escHtml(p.clause)}]</button>`,
      )
      .join('');
    bindLineClicks($('provedList'));
    $('certificatePre').textContent = lastCheck.certificateText ?? '';
  } else {
    provedCard.hidden = true;
  }

  if (lastCheck?.counts) {
    const c = lastCheck.counts;
    countsCard.hidden = false;
    const metrics: Array<[string, number]> = [
      ['Queries', c.queries],
      ['Theory checks', c.theoryChecks],
      ['Refuted', c.refuted],
      ['Models', c.models],
      ['Lemmas reused', c.lemmasReused],
      ['BDD nodes', c.nodes],
      ['Tableaus', c.tableaus],
      ['Splits', c.splits],
      ['Omega tests', c.omegaTests],
    ];
    $('countsGrid').innerHTML = metrics
      .map(
        ([lbl, val]) =>
          `<div class="count-cell"><div class="count-val">${val.toLocaleString()}</div><div class="count-lbl">${escHtml(lbl)}</div></div>`,
      )
      .join('');
  } else {
    countsCard.hidden = true;
  }
}

// ---------------------------------------------------------------------------
// Inspector Tab 3: Core / Expanded / LLVM IR / C Header
// ---------------------------------------------------------------------------

async function refreshIrPane(): Promise<void> {
  const active = getActiveTab();
  if (!active) return;
  const bits = Number($<HTMLSelectElement>('selectUsizeBits').value) === 32 ? 32 : 64;
  const res = await client.emit(active.name, buildWorkspaceVfs(), bits);
  lastEmit = res;
  renderIrView();
}

function renderIrView(): void {
  const view = $('irCodeView');
  if (!lastEmit) {
    view.textContent = 'Checking & lowering…';
    return;
  }
  if (!lastEmit.ok) {
    const msg =
      lastEmit.error ??
      lastEmit.errors?.map((e) => `line ${e.line}: ${e.message} [${e.clause}]`).join('\n') ??
      'Program has errors.';
    view.textContent = msg;
    return;
  }
  switch (activeIrSubTab) {
    case 'llvm':
      view.textContent = lastEmit.llvmIr ?? '';
      break;
    case 'c':
      view.textContent = lastEmit.cHeader ?? '';
      break;
    case 'core':
      view.textContent = lastEmit.coreText ?? '';
      break;
    case 'expanded':
      view.textContent = lastEmit.expandedText ?? '';
      break;
  }
}

function switchInspectorTab(which: 'run' | 'proofs' | 'ir'): void {
  activeInspectorTab = which;
  document.querySelectorAll<HTMLButtonElement>('.insp-tab').forEach((btn) => {
    const active = btn.dataset.insp === which;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-selected', String(active));
  });
  $('inspRun').hidden = which !== 'run';
  $('inspProofs').hidden = which !== 'proofs';
  $('inspIr').hidden = which !== 'ir';
  if (which === 'ir') {
    void refreshIrPane();
  }
}

// ---------------------------------------------------------------------------
// Slide-Over Examples Library Drawer (Hyades Preview / Pin UX)
// ---------------------------------------------------------------------------

function loadExampleEntry(entry: ExampleEntry, asPreview: boolean): void {
  const fileNames = Object.keys(entry.files);
  if (fileNames.length > 1) {
    // Multi-file bundle (e.g. 6-file settings service or ordered_search + ordering):
    // open sibling modules cleanly as tabs and focus entryFile!
    for (const fname of fileNames) {
      if (fname !== entry.entryFile) {
        createOrFocusTab(fname, entry.files[fname], false);
      }
    }
    createOrFocusTab(entry.entryFile, entry.files[entry.entryFile], false);
    toast(`Opened ${fileNames.length}-module workspace: ${entry.name}`);
    return;
  }
  createOrFocusTab(entry.entryFile, entry.files[entry.entryFile], asPreview);
}

function renderLibraryDrawer(filter = ''): void {
  const q = filter.trim().toLowerCase();
  const grouped = new Map<string, ExampleEntry[]>();
  for (const ex of EXAMPLES_CATALOG) {
    if (
      q &&
      !ex.name.toLowerCase().includes(q) &&
      !ex.description.toLowerCase().includes(q) &&
      !ex.category.toLowerCase().includes(q)
    ) {
      continue;
    }
    const list = grouped.get(ex.category) ?? [];
    list.push(ex);
    grouped.set(ex.category, list);
  }

  const host = $('libraryList');
  if (grouped.size === 0) {
    host.innerHTML = '<div style="color:var(--muted)">No examples match your filter.</div>';
    return;
  }

  host.innerHTML = Array.from(grouped.entries())
    .map(
      ([cat, items]) => `<div>
        <div class="lib-cat-title">${escHtml(cat)}</div>
        ${items
          .map(
            (ex) => `<button type="button" class="lib-item" data-exid="${escHtml(ex.id)}">
              <span class="lib-item-name">${escHtml(ex.name)}</span>
              <span class="lib-item-desc">${escHtml(ex.description)}</span>
            </button>`,
          )
          .join('')}
      </div>`,
    )
    .join('');

  host.querySelectorAll<HTMLButtonElement>('[data-exid]').forEach((btn) => {
    let clickTimer: number | null = null;
    const ex = EXAMPLES_CATALOG.find((e) => e.id === btn.dataset.exid)!;

    btn.addEventListener('click', () => {
      if (clickTimer !== null) {
        window.clearTimeout(clickTimer);
        clickTimer = null;
        return;
      }
      clickTimer = window.setTimeout(() => {
        clickTimer = null;
        loadExampleEntry(ex, true);
        host.querySelectorAll('.lib-item').forEach((b) => b.classList.remove('selected'));
        btn.classList.add('selected');
      }, 220);
    });

    btn.addEventListener('dblclick', () => {
      if (clickTimer !== null) {
        window.clearTimeout(clickTimer);
        clickTimer = null;
      }
      loadExampleEntry(ex, false);
      $('libraryDrawer').hidden = true;
      toast(`Pinned ${ex.entryFile}`);
    });
  });
}

// ---------------------------------------------------------------------------
// Wire All Toolbar, Resizer & Global Shortcuts
// ---------------------------------------------------------------------------

function bindUiEvents(): void {
  // Worker status pill
  client.onStatusChange = (status, detail) => {
    const dot = $('statusDot');
    dot.className = `status-dot ${status}`;
    $('statusText').textContent = detail ?? status;
    $('btnCancelCheck').hidden = status !== 'checking';
  };

  $('btnCancelCheck').addEventListener('click', () => {
    client.cancelInFlightChecks();
    toast('Cancelled active solver check');
  });

  // Tab bar clicks & double-click rename/pin
  $('tabList').addEventListener('click', (e) => {
    const closeBtn = (e.target as HTMLElement).closest<HTMLElement>('[data-close]');
    if (closeBtn) {
      e.stopPropagation();
      closeTab(closeBtn.dataset.close!);
      return;
    }
    const tabEl = (e.target as HTMLElement).closest<HTMLElement>('[data-tid]');
    if (tabEl) switchToTab(tabEl.dataset.tid!);
  });

  $('tabList').addEventListener('dblclick', (e) => {
    const tabEl = (e.target as HTMLElement).closest<HTMLElement>('[data-tid]');
    if (!tabEl) return;
    const tab = tabs.find((t) => t.id === tabEl.dataset.tid);
    if (!tab) return;
    if (tab.isPreview) {
      tab.isPreview = false;
      renderTabs();
      saveTabsToStorage();
      toast(`Pinned ${tab.name}`);
      return;
    }
    const nextName = window.prompt('Rename module tab:', tab.name)?.trim();
    if (nextName && nextName !== tab.name) {
      tab.name = nextName;
      renderTabs();
      saveTabsToStorage();
      schedulePipeline(true);
    }
  });

  const newScratchTab = () => {
    createOrFocusTab(
      uniqueTabName('scratch.rails'),
      'pub control compute(x: u32) ■ ok {value: u32}\n│ ■ ok {x}\n╵\n',
      false,
    );
    editor.focus();
  };

  $('btnNew').addEventListener('click', newScratchTab);
  $('btnAddTab').addEventListener('click', newScratchTab);

  $('btnOpen').addEventListener('click', () => $('hiddenFileInput').click());
  $('hiddenFileInput').addEventListener('change', (e) => {
    const input = e.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      createOrFocusTab(file.name, String(reader.result ?? ''), false);
      toast(`Opened ${file.name}`);
    };
    reader.readAsText(file);
    input.value = '';
  });

  const saveActiveFile = () => {
    syncActiveTabContent();
    const active = getActiveTab();
    if (!active) return;
    const blob = new Blob([active.content], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = active.name;
    a.click();
    URL.revokeObjectURL(url);
    active.modified = false;
    renderTabs();
    saveTabsToStorage();
    toast(`Saved ${active.name}`);
  };
  $('btnSave').addEventListener('click', saveActiveFile);

  $('btnFormat').addEventListener('click', () => void runFormat());
  $('btnCheckRun').addEventListener('click', () => void runCheckAndBatch());
  $('btnRunBatch').addEventListener('click', () => void runCheckAndBatch());

  $('btnShare').addEventListener('click', async () => {
    syncActiveTabContent();
    const active = getActiveTab();
    const hash = await encodeWorkspaceHash({
      active: active?.name ?? '',
      tabs: tabs.map((t) => ({ name: t.name, content: t.content })),
    });
    window.history.replaceState(null, '', hash);
    const fullUrl = window.location.href;
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(fullUrl);
      toast('Shareable workspace URL copied to clipboard!');
    } else {
      toast('Workspace encoded into page URL hash');
    }
  });

  $('btnToggleAssist').addEventListener('click', () => {
    prefs.showAssist = !prefs.showAssist;
    savePrefs();
    applyPreferences();
  });

  // Library Drawer & Typing Guide Modal
  $('btnLibrary').addEventListener('click', () => {
    const drawer = $('libraryDrawer');
    drawer.hidden = !drawer.hidden;
    if (!drawer.hidden) {
      renderLibraryDrawer($<HTMLInputElement>('librarySearch').value);
      $<HTMLInputElement>('librarySearch').focus();
    }
  });
  $('btnCloseLibrary').addEventListener('click', () => {
    $('libraryDrawer').hidden = true;
  });
  $('librarySearch').addEventListener('input', (e) => {
    renderLibraryDrawer((e.target as HTMLInputElement).value);
  });

  $('btnGuide').addEventListener('click', () => {
    $('guideModal').hidden = false;
  });
  $('btnCloseGuide').addEventListener('click', () => {
    $('guideModal').hidden = true;
  });
  $('guideModal').addEventListener('click', (e) => {
    if (e.target === $('guideModal')) $('guideModal').hidden = true;
  });

  // Status bar quick toggles
  $('toggleAutoGlyphs').addEventListener('click', () => {
    prefs.autoGlyphs = !prefs.autoGlyphs;
    savePrefs();
    applyPreferences();
  });
  $('toggleFont').addEventListener('click', () => {
    prefs.font = prefs.font === 'dejavu' ? 'juliamono' : 'dejavu';
    savePrefs();
    applyPreferences();
  });
  $('toggleLineHeight').addEventListener('click', () => {
    prefs.joinedRails = !prefs.joinedRails;
    savePrefs();
    applyPreferences();
  });
  $('toggleTheme').addEventListener('click', () => {
    const cur = resolveHalcyonTheme(prefs.theme);
    const nextId = cur.light ? prefs.lastDarkTheme : prefs.lastLightTheme;
    selectHalcyonTheme(nextId);
  });

  // Top-rail Halcyon Display Theme menu
  const themeToggle = $('btnThemeToggle');
  const themeMenu = $('themeMenu');
  const closeThemeMenu = () => {
    themeMenu.hidden = true;
    themeToggle.setAttribute('aria-expanded', 'false');
  };
  themeToggle.addEventListener('click', (e) => {
    e.stopPropagation();
    const willOpen = themeMenu.hidden;
    themeMenu.hidden = !willOpen;
    themeToggle.setAttribute('aria-expanded', String(willOpen));
  });
  themeMenu.addEventListener('click', (e) => {
    const opt = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-theme-id]');
    if (!opt?.dataset.themeId) return;
    selectHalcyonTheme(opt.dataset.themeId);
    closeThemeMenu();
  });
  document.addEventListener('click', (e) => {
    if (!themeMenu.hidden && !(e.target as HTMLElement).closest('.theme-control')) {
      closeThemeMenu();
    }
  });

  // Inspector tabs
  document.querySelectorAll<HTMLButtonElement>('.insp-tab').forEach((btn) => {
    btn.addEventListener('click', () => {
      switchInspectorTab(btn.dataset.insp as 'run' | 'proofs' | 'ir');
    });
  });

  // Interactive Runner controls
  $('selectControl').addEventListener('change', () => {
    const name = $<HTMLSelectElement>('selectControl').value;
    const ctrl = knownControls.find((c) => c.name === name && !c.isExtern);
    interactiveEntryName = name;
    resetInteractiveState();
    if (ctrl) renderEntryParamsForm(ctrl);
  });
  $('btnStartInteractive').addEventListener('click', () => {
    interactiveSteps = [];
    void executeInteractiveStep();
  });
  $('btnResetInteractive').addEventListener('click', () => {
    resetInteractiveState();
    toast('Interactive stepper reset');
  });

  // Certificate independent re-validation
  $('btnRevalidateCerts').addEventListener('click', async () => {
    if (!lastCheck?.certificateText) return;
    const res = await client.validateCertificates(lastCheck.certificateText);
    const lbl = $('revalidateToast');
    lbl.hidden = false;
    lbl.textContent = res.ok
      ? `✓ Independent kernel validated ${res.validatedCount} proof certificates from [V5] text alone.`
      : `✗ Kernel rejected certificate text: ${res.error}`;
  });

  // IR sub-tabs
  $('irSubTabs').addEventListener('click', (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>('[data-ir]');
    if (!btn) return;
    activeIrSubTab = btn.dataset.ir as 'llvm' | 'c' | 'core' | 'expanded';
    $('irSubTabs')
      .querySelectorAll('.seg-btn')
      .forEach((b) => b.classList.toggle('active', b === btn));
    renderIrView();
  });
  $('selectUsizeBits').addEventListener('change', () => void refreshIrPane());
  $('btnCopyIr').addEventListener('click', async () => {
    const text = $('irCodeView').textContent ?? '';
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      toast('Copied lowered output to clipboard');
    }
  });

  // Split Pane Resizer
  const resizer = $('splitResizer');
  const insp = $('inspectorPane');
  const split = $('workspaceSplit');
  resizer.addEventListener('mousedown', (startEv) => {
    startEv.preventDefault();
    resizer.classList.add('dragging');
    const onMove = (ev: MouseEvent) => {
      const rect = split.getBoundingClientRect();
      const rightWidth = Math.min(Math.max(300, rect.right - ev.clientX), rect.width * 0.72);
      insp.style.flex = `0 0 ${rightWidth}px`;
      insp.style.width = `${rightWidth}px`;
    };
    const onUp = () => {
      resizer.classList.remove('dragging');
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  });
  resizer.addEventListener('dblclick', () => {
    insp.style.flex = '0 0 42%';
    insp.style.width = '42%';
  });

  // Global document shortcuts (matching Hyades)
  document.addEventListener(
    'keydown',
    (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
        e.preventDefault();
        saveActiveFile();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'o') {
        e.preventDefault();
        $('hiddenFileInput').click();
      } else if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
        e.preventDefault();
        void runCheckAndBatch();
      } else if (e.key === 'Escape') {
        $('guideModal').hidden = true;
        $('libraryDrawer').hidden = true;
        $('themeMenu').hidden = true;
        $('btnThemeToggle').setAttribute('aria-expanded', 'false');
      }
    },
    true,
  );
}

// ---------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------

async function boot(): Promise<void> {
  createMonacoEditor();
  renderAssistStrip();
  bindUiEvents();
  applyPreferences();
  await restoreInitialTabs();

  // Auto-run batch scenarios on welcome.rails so first-time visitors see green PASS cards immediately!
  await client.whenReady();
  const active = getActiveTab();
  if (active && active.name === 'welcome.rails') {
    const batch = await client.runDirectives(active.name, buildWorkspaceVfs());
    renderBatchResults(batch);
  }
}

void boot();
