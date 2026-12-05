export interface CompilerError {
  file: string | null;
  control: string | null;
  line: number;
  clause: string;
  message: string;
  counterexample: string | null;
}

export interface CompilerWarning {
  control: string;
  line: number;
  clause: string;
  message: string;
}

export interface ParameterInfo {
  name: string;
  ty: string;
  passMode: 'value' | 'shared' | 'exclusive' | 'move_must';
  defaultValue: string;
}

export interface AlternativeField {
  name: string;
  ty: string;
}

export interface AlternativeInfo {
  name: string;
  fields: AlternativeField[];
}

export interface ControlInfo {
  name: string;
  coreName: string;
  public: boolean;
  isAsync: boolean;
  isExtern: boolean;
  isPure: boolean;
  faults: boolean;
  parameters: ParameterInfo[];
  contract: AlternativeInfo[];
  uses: string[];
}

export interface DirectiveSummary {
  line: number;
  kind: 'run' | 'check' | 'reject' | 'warn';
  summary: string;
}

export interface AnalyzeResponse {
  ok: boolean;
  stage?: string;
  errors: CompilerError[];
  warnings?: CompilerWarning[];
  controls?: ControlInfo[];
  directives?: DirectiveSummary[];
}

export interface ProvedObligation {
  control: string;
  line: number;
  clause: string;
}

export interface SolverCounts {
  summary: string;
  queries: number;
  candidates: number;
  lemmasReused: number;
  theoryChecks: number;
  rows: number;
  refuted: number;
  models: number;
  premises: number;
  nodes: number;
  tableaus: number;
  exchanges: number;
  entries: number;
  splits: number;
  omegaTests: number;
  splinters: number;
}

export interface CheckResponse {
  ok: boolean;
  stage: string;
  timedOut?: boolean;
  errors: CompilerError[];
  warnings: CompilerWarning[];
  proved: ProvedObligation[];
  certificateCount: number;
  certificateText: string | null;
  validatedCount: number | null;
  counts: SolverCounts | null;
}

export interface EmitResponse {
  ok: boolean;
  error?: string;
  errors?: CompilerError[];
  coreText?: string;
  expandedText?: string;
  llvmIr?: string;
  cHeader?: string;
}

export interface ScenarioResult {
  line: number;
  summary: string;
  directive: string;
  passed: boolean;
  compared: boolean;
  failures: string[];
  rules: Record<string, number>;
}

export interface RunDirectivesResponse {
  ok: boolean;
  totalRuns: number;
  passedRuns: number;
  scenarios: ScenarioResult[];
  overallFailures?: string[];
}

export interface ReplayStep {
  kind: 'call' | 'waiting' | 'turn' | 'cancel_root';
  control?: string;
  completionType?: 'returned' | 'fault';
  alternative?: string;
  payload?: string[];
  faultMessage?: string;
  writes?: Array<{ index: number; value: string }>;
  choice?: number;
}

export interface StepHistoryItem {
  stepIndex: number;
  kind: string;
  label: string;
  detail: string;
}

export interface PromptFieldInfo {
  name: string;
  ty: string;
  defaultValue: string;
}

export interface PromptAlternativeInfo {
  name: string;
  fields: PromptFieldInfo[];
}

export interface WritableParamInfo {
  index: number;
  name: string;
  ty: string;
  currentValue: string;
}

export type InteractivePrompt =
  | {
      promptKind: 'call';
      control: string;
      isAsync: boolean;
      isCancellable: boolean;
      canCancelRoot: boolean;
      faults: boolean;
      arguments: string[];
      writableParams: WritableParamInfo[];
      alternatives: PromptAlternativeInfo[];
    }
  | {
      promptKind: 'waiting';
      canCancelRoot: boolean;
      options: Array<{ choice: number; control: string; arguments: string[] }>;
    };

export interface StuckInfo {
  state: number;
  clause: string;
  control: string;
  line: number;
  detail: string;
}

export interface StepInteractiveResponse {
  ok: boolean;
  error?: string;
  errors?: CompilerError[];
  status?: 'paused' | 'finished';
  prompt?: InteractivePrompt;
  endKind?: string;
  oracleEnd?: string;
  erasedEnd?: string;
  parity?: 'same' | 'not_compared' | 'differ';
  diffDetail?: string | null;
  stuck?: StuckInfo | null;
  history?: StepHistoryItem[];
  trace?: string[];
  stepsExecuted?: number;
  rules?: Record<string, number>;
  savedDirective?: string | null;
}
