import spendRails from '../../../../v2/tests/slice1_surface/spend.rails?raw';
import showFileScalarRails from '../../../../v2/tests/slice1_surface/show_file.rails?raw';
import loopsAndPathsRails from '../../../../v2/tests/slice1_surface/loops_and_paths.rails?raw';
import groupsAndAutoRails from '../../../../v2/tests/slice1_surface/groups_and_auto.rails?raw';
import recursionRails from '../../../../v2/tests/slice1_surface/recursion.rails?raw';

import showFileResourceRails from '../../../../v2/tests/slice2_surface/show_file_resource.rails?raw';
import boundariesAndFaultsRails from '../../../../v2/tests/slice2_surface/boundaries_and_faults.rails?raw';
import recordsAndVariantsRails from '../../../../v2/tests/slice2_surface/records_and_variants.rails?raw';
import collectionsAndForeachRails from '../../../../v2/tests/slice2_surface/collections_and_foreach.rails?raw';
import outcomeTypesRails from '../../../../v2/tests/slice2_surface/outcome_types.rails?raw';

import borrowsAndVariantsRails from '../../../../v2/tests/slice3_surface/borrows_and_variants.rails?raw';
import viewsAndLoopsRails from '../../../../v2/tests/slice3_surface/views_and_loops.rails?raw';
import tasksAndCancelRails from '../../../../v2/tests/slice4_surface/tasks_and_cancel.rails?raw';

import retryClientCorpus from '../../../../docs/v2/corpus/programs/retry_client.txt?raw';
import parserCorpus from '../../../../docs/v2/corpus/programs/parser.txt?raw';
import interpreterCorpus from '../../../../docs/v2/corpus/programs/interpreter.txt?raw';
import orderedSearchCorpus from '../../../../docs/v2/corpus/library/ordered_search.txt?raw';
import orderingCorpus from '../../../../docs/v2/corpus/library/ordering.txt?raw';

import settingsHttp from '../../../../docs/v2/corpus/settings/http.txt?raw';
import settingsJsonFile from '../../../../docs/v2/corpus/settings/json_file.txt?raw';
import settingsLoopback from '../../../../docs/v2/corpus/settings/loopback_http.txt?raw';
import settingsMain from '../../../../docs/v2/corpus/settings/main.txt?raw';
import settingsServer from '../../../../docs/v2/corpus/settings/server.txt?raw';
import settingsStore from '../../../../docs/v2/corpus/settings/settings.txt?raw';

export interface ExampleEntry {
  id: string;
  name: string;
  category: string;
  description: string;
  entryFile: string;
  files: Record<string, string>;
}

/**
 * First-visit show-off program (`welcome.rails`):
 * Demonstrates contracts, preconditions (`⊢`), postconditions (`⇐`), vertical `Δ`
 * decisions, bounded `↻` retry loops with `║` double rails and loop invariants,
 * linear `▾` resource cleanup on every path, `╞═` path convergence, and `//! run` tests.
 */
export const WELCOME_SHOWOFF_RAILS = `┄ Welcome to the Villanelle v2 Rails Workbench!
┄
┄ Quick authoring tips (try editing right inside the rails below):
┄   • Press Enter anywhere inside │ or ║ — Smart Rails continues or steps rails automatically.
┄   • Type plain ASCII words + Space:  delta → Δ   exit → ■   where → ⊢   move → ▾   => → →
┄   • Press [ on an empty │ rail to morph it into a path junction (╞═ or ╠═).
┄   • Press ⌃/⌘+Enter to Check & Run, ⇧⌥F to Format ([G10]), or click 📚 Library on the right!

extern resource session on fault release

extern control connect(endpoint: &string)
    ■ opened {vault: session} │ busy │ denied
    uses net.connect
extern control fetch_secret(vault: &session, key: &string)
    ■ found {secret: string} │ missing │ corrupted
    uses net.read
extern control close_session(vault: session) ■ closed uses net.write

┄ Connect with bounded retries on \`busy\`, read \`key\`, and always close \`vault\`.
pub control read_vault(endpoint: &string, key: &string, max_tries: u32)
    ⊢ max_tries ≥ 1
    ■ ok {secret: string, tries: u32} ⇐ tries ≥ 1 ∧ tries ≤ max_tries
    ■ not_found
    ■ busy_exhausted {tries: u32} ⇐ tries = max_tries
    ■ denied
    ■ failed
    uses net.connect, net.read, net.write
│ ↻ attempt(tried: u32 := 0)
│ ║ ⊢ tried < max_tries
│ ║ Δ connect(endpoint)
│ ║ ├ opened {vault} → □ connected {vault: ▾vault, tries: tried + 1}
│ ║ ├ denied         → ■ denied
│ ║ └ busy
│ ║ ? tried + 1 = max_tries → ■ busy_exhausted {tried + 1}
│ ║ ↑ attempt(tried + 1)
│
╞═ connected
│ ┆ Δ fetch_secret(vault, key)
│ ┆ ├ found {secret}
│ ┆ ├ missing
│ ┆ └ corrupted
│ ┆ Δ close_session(▾vault): closed
│
╞═ found:     ■ ok {secret, tries}
╞═ missing:   ■ not_found
╞═ corrupted: ■ failed
╵

//! check
//! run read_vault("vault.local", "api_key", 3) with [connect -> denied] => done denied
//! run read_vault("vault.local", "api_key", 2) with [connect -> busy; connect -> busy] => done busy_exhausted {2}
//! run read_vault("vault.local", "api_key", 3) with [connect -> busy; connect -> opened {session#1}; fetch_secret -> found {"s3cr3t"}; close_session -> closed] => done ok {"s3cr3t", 2}
//! run read_vault("vault.local", "api_key", 3) with [connect -> opened {session#1}; fetch_secret -> corrupted; close_session -> closed] => done failed
`;

export const EXAMPLES_CATALOG: readonly ExampleEntry[] = [
  {
    id: 'welcome',
    name: 'welcome.rails — Vault Session Tour',
    category: '1. Featured Show-Off',
    description: 'Bounded retries (↻/⊢), linear session cleanup (▾), path junctions (╞═), and interactive host calls.',
    entryFile: 'welcome.rails',
    files: { 'welcome.rails': WELCOME_SHOWOFF_RAILS },
  },
  {
    id: 'retry_client',
    name: 'retry_client.rails — Async Backoff Client',
    category: '1. Featured Show-Off',
    description: 'Async exponential backoff with overflow-safe u32 doubling, connection cleanup, and cancellation.',
    entryFile: 'retry_client.rails',
    files: { 'retry_client.rails': retryClientCorpus },
  },
  {
    id: 'spend',
    name: 'spend.rails — Preconditions & Checked Math',
    category: '2. Proofs & Contracts',
    description: 'Proving underflow unreachable (→ ⊥) in both canonical Rails and braced plain form ([G9]).',
    entryFile: 'spend.rails',
    files: { 'spend.rails': spendRails },
  },
  {
    id: 'loops_and_paths',
    name: 'loops_and_paths.rails — Loop Invariants',
    category: '2. Proofs & Contracts',
    description: 'Loops as decisions (↻ / □ / ↑), arithmetic invariants, and multi-outcome path routing.',
    entryFile: 'loops_and_paths.rails',
    files: { 'loops_and_paths.rails': loopsAndPathsRails },
  },
  {
    id: 'groups_and_auto',
    name: 'groups_and_auto.rails — Outcome Groups (…)',
    category: '2. Proofs & Contracts',
    description: 'Composable outcome groups, `■ auto` inference, and `forward` delegation.',
    entryFile: 'groups_and_auto.rails',
    files: { 'groups_and_auto.rails': groupsAndAutoRails },
  },
  {
    id: 'recursion',
    name: 'recursion.rails — Recursive Controls',
    category: '2. Proofs & Contracts',
    description: 'Direct and mutual recursion across controls with host trace verification.',
    entryFile: 'recursion.rails',
    files: { 'recursion.rails': recursionRails },
  },
  {
    id: 'show_file_resource',
    name: 'show_file_resource.rails — Linear File Handle',
    category: '3. Resources, Data & Faults',
    description: 'Linear `must` resource handle guaranteed closed on both success and read failure.',
    entryFile: 'show_file_resource.rails',
    files: { 'show_file_resource.rails': showFileResourceRails },
  },
  {
    id: 'show_file_scalar',
    name: 'show_file.rails — Classic Path Convergence',
    category: '3. Resources, Data & Faults',
    description: 'Section 2 of surface.md: `╞═ decoded ∧ closed` vs `╞═ read.failed ∨ close.failed ∨ invalid`.',
    entryFile: 'show_file.rails',
    files: { 'show_file.rails': showFileScalarRails },
  },
  {
    id: 'boundaries_and_faults',
    name: 'boundaries_and_faults.rails — Fault Boundaries',
    category: '3. Resources, Data & Faults',
    description: 'Lexical contingencies, named `supervise` boundaries, `recover ↑`, and `on fault release`.',
    entryFile: 'boundaries_and_faults.rails',
    files: { 'boundaries_and_faults.rails': boundariesAndFaultsRails },
  },
  {
    id: 'records_and_variants',
    name: 'records_and_variants.rails — Structs & Variants',
    category: '3. Resources, Data & Faults',
    description: 'Algebraic variants, struct unpacking, and exhaustive variant decisions.',
    entryFile: 'records_and_variants.rails',
    files: { 'records_and_variants.rails': recordsAndVariantsRails },
  },
  {
    id: 'collections_and_foreach',
    name: 'collections.rails — Vectors, Maps & ∀ Loops',
    category: '3. Resources, Data & Faults',
    description: 'Vectors, `⇀` maps, `∀ x ∈ items` traversal, and proved in-bounds indexing.',
    entryFile: 'collections.rails',
    files: { 'collections.rails': collectionsAndForeachRails },
  },
  {
    id: 'outcome_types',
    name: 'outcome_types.rails — Captured Outcomes',
    category: '3. Resources, Data & Faults',
    description: '`capture` outcomes as first-class linear values settled later on another path.',
    entryFile: 'outcome_types.rails',
    files: { 'outcome_types.rails': outcomeTypesRails },
  },
  {
    id: 'borrows_and_variants',
    name: 'borrows_and_variants.rails — Origins & Borrows',
    category: '4. Borrows, Views & Tasks',
    description: 'Shared `&` and exclusive `&~` borrows, origin tracking (`∈`), and variant projections.',
    entryFile: 'borrows_and_variants.rails',
    files: { 'borrows_and_variants.rails': borrowsAndVariantsRails },
  },
  {
    id: 'views_and_loops',
    name: 'views_and_loops.rails — View Structs',
    category: '4. Borrows, Views & Tasks',
    description: 'Zero-copy `view struct` slices narrowed across loop iterations.',
    entryFile: 'views_and_loops.rails',
    files: { 'views_and_loops.rails': viewsAndLoopsRails },
  },
  {
    id: 'tasks_and_cancel',
    name: 'tasks_and_cancel.rails — Structured Tasks',
    category: '4. Borrows, Views & Tasks',
    description: 'Task sets (`tasks<worker>`), `spawn ... into`, `await next`, and structured cancellation.',
    entryFile: 'tasks_and_cancel.rails',
    files: { 'tasks_and_cancel.rails': tasksAndCancelRails },
  },
  {
    id: 'ordered_search',
    name: 'ordered_search + ordering — Generic Binary Search',
    category: '5. Multi-File & Paper Corpus',
    description: 'Two-module generic `lower_bound` / `upper_bound` proved over `ordering.comparator`.',
    entryFile: 'ordered_search.txt',
    files: {
      'ordered_search.txt': orderedSearchCorpus,
      'ordering.txt': orderingCorpus,
    },
  },
  {
    id: 'settings_service',
    name: 'settings/ (6 modules) — HTTP Settings Service',
    category: '5. Multi-File & Paper Corpus',
    description: 'Complete 6-file HTTP key-value service (`main`, `server`, `settings`, `http`, `json_file`, `loopback_http`).',
    entryFile: 'server.txt',
    files: {
      'server.txt': settingsServer,
      'settings.txt': settingsStore,
      'http.txt': settingsHttp,
      'json_file.txt': settingsJsonFile,
      'loopback_http.txt': settingsLoopback,
      'main.txt': settingsMain,
    },
  },
  {
    id: 'corpus_parser',
    name: 'parser.txt — Recursive Descent Parser',
    category: '5. Multi-File & Paper Corpus',
    description: 'Full expression & statement parser from the v2 paper corpus using `box<expr>` and variants.',
    entryFile: 'parser.txt',
    files: { 'parser.txt': parserCorpus },
  },
  {
    id: 'corpus_interpreter',
    name: 'interpreter + parser — Expression Evaluator',
    category: '5. Multi-File & Paper Corpus',
    description: 'Two-module checked interpreter importing `parser.txt`, with environments and recursive evaluation.',
    entryFile: 'interpreter.txt',
    files: {
      'interpreter.txt': interpreterCorpus,
      'parser.txt': parserCorpus,
    },
  },
];
