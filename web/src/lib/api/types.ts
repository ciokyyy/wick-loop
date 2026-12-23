import type { components } from './schema';

type S = components['schemas'];

export type SkillSummary = S['SkillSummary'];
export type SkillDetail = S['SkillDetail'];
export type SkillHistory = S['SkillHistory'];
export type ProjectTool = S['ProjectToolDto'];
export type BuiltinTool = S['BuiltinToolDto'];
export type CraftApp = S['CraftAppDto'];
export type Project = S['ProjectDto'];
export type Folder = S['FolderDto'];
export type McpServer = S['McpServerDto'];
export type McpServerRequest = S['McpServerRequest'];
export type Session = S['SessionDto'];
export type BuildSummary = S['BuildSummary'];
export type Model = S['ModelEntry'];
export type ModelRung = S['ModelRung'];
export type FallbackLadder = S['FallbackLadder'];
export type Settings = S['Settings'];
export type PromptInfo = S['PromptDto'];
export type PromptImage = S['PromptImageDto'];
export type PromptFile = S['PromptFileDto'];
export type ProviderView = S['ProviderView'];
export type LoginView = S['LoginView'];
export type UsageRecord = S['UsageRecord'];
export type UsageView = S['UsageView'];
export type ToolKey = S['ToolKeyDto'];
export type SystemStatus = S['SystemStatusDto'];
export type TokenStatus = S['TokenStatusDto'];
export type TokenTelemetryRow = S['TokenTelemetryRowDto'];
export type ExternalBinaryState = S['ExternalBinaryState'];
export type BinariesStatus = S['BinariesStatusDto'];
export type PluginStatusDto = S['PluginStatusDto'];
export type PluginUpdateRequest = S['PluginUpdateRequest'];
export type PluginLogsDto = S['PluginLogsDto'];
export type ModelCost = S['ModelCostDto'];
export type SessionFiles = S['SessionFilesDto'];
export type SessionFileEntry = S['SessionFileEntryDto'];
export type SessionBlocks = S['SessionBlocksDto'];
export type CompressedBlock = S['CompressedBlockDto'];
export type RestoreBlockResponse = S['RestoreBlockResponseDto'];
export type FoldResponse = S['FoldResponseDto'];
/** `BuildDetail.state` is a Rust `String`; the union keeps `SpecView.svelte`'s banner record exhaustive. */
type BuildState = 'live' | 'ended' | 'superseded' | 'unreadable' | 'complete' | 'quiet';
export type BuildDetail = Omit<S['BuildDetail'], 'state'> & { state: BuildState };
export type DocSummaryDto = S['DocSummaryDto'];
export type DocDto = S['DocDto'];
export type CreateDocRequest = S['CreateDocRequest'];
export type UpdateDocRequest = S['UpdateDocRequest'];
export type AttachDocRequest = S['AttachDocRequest'];
export type AttachedDocDto = S['AttachedDocDto'];

export interface SubagentReport {
  sessionId: string;
  title?: string;
  role: string;
  ticketPath: string;
  status: string;
  summary: string;
  report: string;
}

export interface ContextBreakdown {
  system: number;
  toolDefinitions: number;
  toolCalls: number;
  toolResults: number;
  compression: number;
  conversation: number;
  images: number;
  imageCount: number;
  estimatedTokens: number;
}

export type SessionStatus = 'idle' | 'working' | 'failed' | 'paused';
export type SteerRoute = 'pending' | 'injected' | 'idle' | 'cap' | 'retry';

export type EventKind =
  | 'session_title'
  | 'status'
  | 'prompt'
  | 'assistant_chunk'
  | 'thinking_chunk'
  | 'tool_started'
  | 'tool_finished'
  | 'steer_queued'
  | 'steer_delivered'
  | 'notice'
  | 'compression'
  | 'usage'
  | 'error'
  | 'plugins_changed'
  | 'timing';

export interface SessionEvent {
  v: number;
  seq: number;
  sessionId: string;
  kind: EventKind;
  at: number;
  data: Record<string, unknown>;
}
export type MoveDocRequest = S['MoveDocRequest'];
export type TrackingRequest = S['TrackingRequest'];
export type ApplyIgnoreFixRequest = S['ApplyIgnoreFixRequest'];
export type IgnoreFixPreview = S['IgnoreFixPreview'];
export type IgnoreFixResult = S['IgnoreFixResult'];
export type IgnoreHit = S['IgnoreHit'];
