export function unifiedDiff(before: string, after: string, path = ''): string {
  const a = before.length ? before.replace(/\n$/, '').split('\n') : [];
  const b = after.length ? after.replace(/\n$/, '').split('\n') : [];
  const header = [
    `--- a/${path || 'file'}`,
    `+++ b/${path || 'file'}`,
    `@@ -1,${a.length} +1,${b.length} @@`
  ];
  if (a.length * b.length > 250_000) {
    return [...header, ...a.map((line) => `-${line}`), ...b.map((line) => `+${line}`)].join('\n');
  }
  const table = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      table[i][j] = a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
    }
  }
  const body: string[] = [];
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) {
      body.push(` ${a[i]}`);
      i++;
      j++;
    } else if (table[i + 1][j] >= table[i][j + 1]) {
      body.push(`-${a[i++]}`);
    } else {
      body.push(`+${b[j++]}`);
    }
  }
  while (i < a.length) body.push(`-${a[i++]}`);
  while (j < b.length) body.push(`+${b[j++]}`);
  return [...header, ...body].join('\n');
}
