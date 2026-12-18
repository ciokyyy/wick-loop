import { createParser, defineComponent } from '@openuidev/svelte-lang';
import { createOpenUILibrary } from './library';
import CodeDiff, { schema as codeDiffSchema } from './CodeDiff.svelte';
import Board, { schema as boardSchema } from './Board.svelte';

export const issueLibrary = createOpenUILibrary([
  defineComponent({
    name: 'CodeDiff',
    props: codeDiffSchema,
    description: 'Issue-only review panel for proposed code changes: one or more files, each with path and before/after text or a unified diff, rendered with syntax highlighting',
    component: CodeDiff
  }),
  defineComponent({
    name: 'Board',
    props: boardSchema,
    description: 'Issue-only read-only embedded wickslate editor board from the active project, resolved by page slug and board id',
    component: Board
  })
]);

const issueParser = createParser(issueLibrary.toJSONSchema(), 'MetricGrid');

function invalidCodeDiffNode(node: unknown): boolean {
  if (Array.isArray(node)) return node.some(invalidCodeDiffNode);
  if (!node || typeof node !== 'object') return false;
  const value = node as { type?: unknown; typeName?: unknown; props?: unknown };
  if (value.type === 'element' && value.typeName === 'CodeDiff') {
    const files = (value.props as { files?: unknown } | undefined)?.files;
    if (!Array.isArray(files) || files.length === 0) return true;
    return files.some((entry) => {
      if (!entry || typeof entry !== 'object') return true;
      const file = entry as { path?: unknown; diff?: unknown; before?: unknown; after?: unknown };
      const hasDiff = file.diff !== undefined;
      const hasBefore = file.before !== undefined;
      const hasAfter = file.after !== undefined;
      if (typeof file.path !== 'string' || file.path.trim().length === 0) return true;
      if (!hasDiff && !hasBefore && !hasAfter) return true;
      if (hasDiff && typeof file.diff !== 'string') return true;
      if (hasBefore && typeof file.before !== 'string') return true;
      return hasAfter && typeof file.after !== 'string';
    });
  }
  if (value.type === 'element') return invalidCodeDiffNode(value.props);
  return Object.values(value).some(invalidCodeDiffNode);
}

export function parseIssueOpenUI(source: string) {
  const result = issueParser.parse(source);
  if (!invalidCodeDiffNode(result.root)) return result;
  return {
    ...result,
    meta: {
      ...result.meta,
      errors: [
        ...result.meta.errors,
        {
          code: 'missing-required' as const,
          component: 'CodeDiff',
          path: '/files',
          message: 'CodeDiff requires at least one file with path and diff, before or after'
        }
      ]
    }
  };
}
