export type IssueOpenContext = {
  projectId: string;
  wickslateEnabled: boolean;
  openEditor: ((page: string, board: string) => void) | null;
};

export const ISSUE_CONTEXT = Symbol('issue-open-context');

export function issueContextDefaults(): IssueOpenContext {
  return { projectId: '', wickslateEnabled: true, openEditor: null };
}
