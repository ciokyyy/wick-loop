export type IssueOpenContext = {
  projectId: string;
  wickslateEnabled: boolean;
  openEditor: ((page: string, board: string) => void) | null;
  grillAnswered?: (title: string, questionCount: number) => boolean;
};

export const ISSUE_CONTEXT = Symbol('issue-open-context');

export function issueContextDefaults(): IssueOpenContext {
  return { projectId: '', wickslateEnabled: true, openEditor: null, grillAnswered: () => false };
}
