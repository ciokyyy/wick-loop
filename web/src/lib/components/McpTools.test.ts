import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import type { PluginStatusDto } from '$lib/api/types';
import { pluginStore } from '$lib/plugins/store.svelte';
import McpTools from './McpTools.svelte';

vi.mock('$lib/api', () => ({
  api: {
    listMcpServers: vi.fn(),
    listCraft: vi.fn(),
    getProjectBuiltins: vi.fn(),
    updateProject: vi.fn(),
    listProjects: vi.fn(),
    listApps: vi.fn(),
    addMcpServer: vi.fn(),
    removeMcpServer: vi.fn(),
    mcpLogin: vi.fn(),
    mcpLogout: vi.fn()
  }
}));

const project = { id: 'p1', name: 'wick-loop', root: '/project', tools: [] };
const pluginEntry = (id: string, enabled: boolean): PluginStatusDto => ({
  id, kind: 'builtin', enabled, devMode: false, active: enabled,
  state: enabled ? 'running' : 'disabled', generation: 0, error: null, manifest: null
});

beforeEach(() => {
  pluginStore.loaded = true;
  pluginStore.plugins = [pluginEntry('plugin.craft', true)];
  vi.mocked(api.listCraft).mockResolvedValue([]);
  vi.mocked(api.getProjectBuiltins).mockResolvedValue(
    [
      ['bash', 'Run shell commands'],
      ['read', 'Read files'],
      ['write', 'Write files'],
      ['edit', 'Edit files'],
      ['grep', 'Search text'],
      ['glob', 'Find files'],
      ['find', 'Search workspace'],
      ['websearch', 'Search the web'],
      ['execute', 'Run code'],
      ['spawn', 'Start subagents'],
      ['steer', 'Steer subagents'],
      ['stop', 'Stop subagents'],
      ['result', 'Collect subagent results']
    ].map(([name, description]) => ({ name, description, available: true, enabled: true }))
  );
  vi.mocked(api.listMcpServers).mockResolvedValue([
    { name: 'box', kind: 'http', summary: 'Tailnet box', scope: 'global', gated: false, enabled: true, url: 'https://box.ts.net/mcp', args: [], headers: {}, can_login: true, logged_in: false },
    { name: 'shell', kind: 'stdio', summary: '', scope: 'project', gated: true, enabled: false, command: 'node', args: ['index.js'], headers: {}, can_login: false, logged_in: false }
  ]);
});

afterEach(() => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
});

it('lists each server with its kind, command or url and scope for the Project', async () => {
  render(McpTools, { project, onupdate: vi.fn() });

  expect(await screen.findByText('box')).toBeTruthy();
  expect(screen.queryByRole('region', { name: 'MCP servers' })).toBeNull();
  expect(screen.queryByRole('region', { name: 'Built-in tools' })).toBeNull();
  expect(api.listMcpServers).toHaveBeenCalledWith('p1');
  expect(screen.getByText('http · https://box.ts.net/mcp')).toBeTruthy();
  expect(screen.getByText('stdio · node index.js')).toBeTruthy();
  expect(screen.getByText('global')).toBeTruthy();
  expect(screen.getByText('project')).toBeTruthy();
  const box = screen.getByRole('switch', { name: 'box enabled' });
  expect(box.getAttribute('disabled')).toBeNull();
  expect(box.getAttribute('title')).toBeNull();
  expect(screen.getByRole('button', { name: 'Edit box' })).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Remove box' })).toBeNull();
  expect(screen.getByRole('switch', { name: 'shell enabled' }).getAttribute('aria-checked')).toBe(
    'false'
  );
});

it('leaves Craft app servers to the Craft apps card', async () => {
  vi.mocked(api.listCraft).mockResolvedValue([
    { name: 'shell', label: 'Shell', summary: '', url: '', web: '', installed: true }
  ]);
  render(McpTools, { project, onupdate: vi.fn() });

  expect(await screen.findByText('box')).toBeTruthy();
  expect(screen.queryByText('shell')).toBeNull();
});

it('switches an unlisted server on by adding it to the Project tools', async () => {
  const onupdate = vi.fn();
  vi.mocked(api.updateProject).mockResolvedValue({
    ...project,
    tools: [{ name: 'shell', url: '', enabled: true, kind: 'mcp' }]
  });
  render(McpTools, { project, onupdate });

  await fireEvent.click(await screen.findByRole('switch', { name: 'shell enabled' }));

  await vi.waitFor(() =>
    expect(api.updateProject).toHaveBeenCalledWith('p1', {
      tools: [{ name: 'shell', url: '', enabled: true, kind: 'mcp' }]
    })
  );
  await vi.waitFor(() => expect(onupdate).toHaveBeenCalled());
  await vi.waitFor(() =>
    expect(screen.getByRole('switch', { name: 'shell enabled' }).getAttribute('aria-checked')).toBe(
      'true'
    )
  );
});

it('flips a listed server in place and keeps its url', async () => {
  const onupdate = vi.fn();
  vi.mocked(api.listMcpServers).mockResolvedValue([
    { name: 'box', kind: 'http', summary: 'Tailnet box', scope: 'project', gated: true, enabled: true, headers: {}, args: [], can_login: false, logged_in: false }
  ]);
  const listed = {
    ...project,
    tools: [{ name: 'box', url: 'https://box.ts.net/mcp', enabled: true, kind: 'mcp' as const }]
  };
  vi.mocked(api.updateProject).mockResolvedValue({
    ...listed,
    tools: [{ name: 'box', url: 'https://box.ts.net/mcp', enabled: false, kind: 'mcp' }]
  });
  render(McpTools, { project: listed, onupdate });

  await fireEvent.click(await screen.findByRole('switch', { name: 'box enabled' }));

  await vi.waitFor(() =>
    expect(api.updateProject).toHaveBeenCalledWith('p1', {
      tools: [{ name: 'box', url: 'https://box.ts.net/mcp', enabled: false, kind: 'mcp' }]
    })
  );
  await vi.waitFor(() =>
    expect(screen.getByRole('switch', { name: 'box enabled' }).getAttribute('aria-checked')).toBe(
      'false'
    )
  );
});

it('toggles a global MCP server for this Project', async () => {
  const onupdate = vi.fn();
  vi.mocked(api.updateProject).mockResolvedValue({
    ...project,
    tools: [{ name: 'box', url: '', enabled: false, kind: 'mcp' }]
  });
  render(McpTools, { project, onupdate });

  await fireEvent.click(await screen.findByRole('switch', { name: 'box enabled' }));

  await vi.waitFor(() =>
    expect(api.updateProject).toHaveBeenCalledWith('p1', {
      tools: [{ name: 'box', url: '', enabled: false, kind: 'mcp' }]
    })
  );
  await vi.waitFor(() => expect(onupdate).toHaveBeenCalled());
  await vi.waitFor(() =>
    expect(screen.getByRole('switch', { name: 'box enabled' }).getAttribute('aria-checked')).toBe(
      'false'
    )
  );
});

it('lists built-in tools and toggles one through Project tools', async () => {
  const onupdate = vi.fn();
  const listed = {
    ...project,
    tools: [{ name: 'box', url: 'https://box.ts.net/mcp', enabled: true, kind: 'mcp' as const }]
  };
  vi.mocked(api.updateProject).mockResolvedValue({
    ...listed,
    tools: [...listed.tools, { name: 'bash', url: '', enabled: false, kind: 'builtin' }]
  });
  render(McpTools, { project: listed, onupdate });

  expect(await screen.findByRole('heading', { name: 'Built-in tools' })).toBeTruthy();
  expect(screen.getByText('Run shell commands')).toBeTruthy();
  const bash = screen.getByRole('switch', { name: 'bash enabled' });
  expect(bash.getAttribute('aria-checked')).toBe('true');
  await fireEvent.click(bash);

  await vi.waitFor(() =>
    expect(api.updateProject).toHaveBeenCalledWith('p1', {
      tools: [
        { name: 'box', url: 'https://box.ts.net/mcp', enabled: true, kind: 'mcp' },
        { name: 'bash', url: '', enabled: false, kind: 'builtin' }
      ]
    })
  );
  await vi.waitFor(() =>
    expect(screen.getByRole('switch', { name: 'bash enabled' }).getAttribute('aria-checked')).toBe(
      'false'
    )
  );
});

it('shows a failed save and keeps the switch where it was', async () => {
  vi.mocked(api.listMcpServers).mockResolvedValue([
    { name: 'box', kind: 'http', summary: 'Tailnet box', scope: 'project', gated: true, enabled: true, headers: {}, args: [], can_login: false, logged_in: false }
  ]);
  vi.mocked(api.updateProject).mockRejectedValue(new Error('Project is busy'));
  render(McpTools, { project, onupdate: vi.fn() });

  await fireEvent.click(await screen.findByRole('switch', { name: 'box enabled' }));

  expect(await screen.findByText('Project is busy')).toBeTruthy();
  expect(screen.getByRole('switch', { name: 'box enabled' }).getAttribute('aria-checked')).toBe(
    'true'
  );
});

it('shows a failed server list instead of the empty state', async () => {
  vi.mocked(api.listMcpServers).mockRejectedValue(new Error('mcp.json unreadable'));
  render(McpTools, { project, onupdate: vi.fn() });

  expect(await screen.findByText('mcp.json unreadable')).toBeTruthy();
  expect(screen.queryByText('No MCP servers are configured.')).toBeNull();
});

it('says when the daemon has no MCP server', async () => {
  vi.mocked(api.listMcpServers).mockResolvedValue([]);
  render(McpTools, { project, onupdate: vi.fn() });

  expect(await screen.findByText('No MCP servers are configured.')).toBeTruthy();
});

it('reads the Project again after a server is added', async () => {
  const onupdate = vi.fn();
  vi.mocked(api.addMcpServer).mockResolvedValue(undefined);
  const fresh = { ...project, tools: [{ name: 'demo', url: '', enabled: true }] };
  vi.mocked(api.listProjects).mockResolvedValue([fresh]);
  render(McpTools, { project, onupdate });

  await fireEvent.click(await screen.findByRole('button', { name: 'Add MCP server' }));
  await fireEvent.input(screen.getByLabelText('Name'), { target: { value: 'demo' } });
  await fireEvent.input(screen.getByLabelText('Command'), { target: { value: 'npx' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Add server' }));

  await vi.waitFor(() => expect(api.listProjects).toHaveBeenCalled());
  await vi.waitFor(() => expect(onupdate).toHaveBeenCalledWith(fresh));
});

it('reads an App Project again after a server is added', async () => {
  const onupdate = vi.fn();
  vi.mocked(api.addMcpServer).mockResolvedValue(undefined);
  const appProject = { ...project, id: 'app1', kind: 'app' as const };
  const fresh = { ...appProject, tools: [{ name: 'demo', url: '', enabled: true }] };
  vi.mocked(api.listProjects).mockResolvedValue([]);
  vi.mocked(api.listApps).mockResolvedValue([fresh]);
  render(McpTools, { project: appProject, onupdate });

  await fireEvent.click(await screen.findByRole('button', { name: 'Add MCP server' }));
  await fireEvent.input(screen.getByLabelText('Name'), { target: { value: 'demo' } });
  await fireEvent.input(screen.getByLabelText('Command'), { target: { value: 'npx' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Add server' }));

  await vi.waitFor(() => expect(api.listApps).toHaveBeenCalled());
  await vi.waitFor(() => expect(onupdate).toHaveBeenCalledWith(fresh));
});

it('opens a server for editing', async () => {
  render(McpTools, { project, onupdate: vi.fn() });

  await fireEvent.click(await screen.findByRole('button', { name: 'Edit shell' }));

  expect(await screen.findByText('Edit shell')).toBeTruthy();
});

it('removes a server and refreshes the Project', async () => {
  const onupdate = vi.fn();
  vi.mocked(api.removeMcpServer).mockResolvedValue(undefined);
  const listed = { ...project, tools: [{ name: 'shell', url: '', enabled: false }] };
  const fresh = { ...project, tools: [] };
  vi.mocked(api.listProjects).mockResolvedValue([fresh]);
  render(McpTools, { project: listed, onupdate });
  const calls = vi.mocked(api.listMcpServers).mock.calls.length;

  await fireEvent.click(await screen.findByRole('button', { name: 'Remove shell' }));

  await vi.waitFor(() => expect(api.removeMcpServer).toHaveBeenCalledWith('shell'));
  await vi.waitFor(() => expect(vi.mocked(api.listMcpServers).mock.calls.length).toBe(calls + 1));
  await vi.waitFor(() => expect(onupdate).toHaveBeenCalledWith(fresh));
});

it('shows a failed remove', async () => {
  vi.mocked(api.removeMcpServer).mockRejectedValue(new Error('mcp.json is locked'));
  render(McpTools, { project, onupdate: vi.fn() });

  await fireEvent.click(await screen.findByRole('button', { name: 'Remove shell' }));

  expect(await screen.findByText('mcp.json is locked')).toBeTruthy();
});

it('offers Log in to a server that can log in, Log out once it has, and nothing to the others', async () => {
  vi.mocked(api.listMcpServers).mockResolvedValue([
    { name: 'box', kind: 'http', summary: '', scope: 'global', gated: false, enabled: true, url: 'https://box.ts.net/mcp', args: [], headers: {}, can_login: true, logged_in: false },
    { name: 'done', kind: 'http', summary: '', scope: 'global', gated: false, enabled: true, url: 'https://done.ts.net/mcp', args: [], headers: {}, can_login: true, logged_in: true },
    { name: 'shell', kind: 'stdio', summary: '', scope: 'project', gated: true, enabled: false, command: 'node', args: [], headers: {}, can_login: false, logged_in: false }
  ]);
  render(McpTools, { project, onupdate: vi.fn() });

  expect(await screen.findByRole('button', { name: 'Log in to box' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Log out of done' })).toBeTruthy();
  expect(screen.queryByRole('button', { name: /Log (in to|out of) shell/ })).toBeNull();
});

it('opens the tab in the click and points it at the consent page', async () => {
  const tab = { location: { href: '' }, opener: {}, close: vi.fn() };
  const open = vi.spyOn(window, 'open').mockReturnValue(tab as unknown as Window);
  vi.mocked(api.mcpLogin).mockResolvedValue({ url: 'https://provider.example/consent' });
  render(McpTools, { project, onupdate: vi.fn() });

  await fireEvent.click(await screen.findByRole('button', { name: 'Log in to box' }));

  await vi.waitFor(() => expect(tab.location.href).toBe('https://provider.example/consent'));
  expect(open).toHaveBeenCalledWith('', '_blank');
  expect(api.mcpLogin).toHaveBeenCalledWith('box');
  expect(tab.close).not.toHaveBeenCalled();
});

it('closes the blank tab and shows the daemon text when Log in fails', async () => {
  const tab = { location: { href: '' }, opener: {}, close: vi.fn() };
  vi.spyOn(window, 'open').mockReturnValue(tab as unknown as Window);
  vi.mocked(api.mcpLogin).mockRejectedValue(new Error('Set Base URL in Settings before logging in to an MCP server.'));
  render(McpTools, { project, onupdate: vi.fn() });

  await fireEvent.click(await screen.findByRole('button', { name: 'Log in to box' }));

  expect(await screen.findByText(/Set Base URL in Settings/)).toBeTruthy();
  expect(tab.close).toHaveBeenCalled();
});

it('says so when the browser blocks the tab, and does not call the daemon', async () => {
  vi.spyOn(window, 'open').mockReturnValue(null);
  render(McpTools, { project, onupdate: vi.fn() });

  await fireEvent.click(await screen.findByRole('button', { name: 'Log in to box' }));

  expect(await screen.findByText(/Allow pop-ups/)).toBeTruthy();
  expect(api.mcpLogin).not.toHaveBeenCalled();
});

it('logs out and reloads the list', async () => {
  vi.mocked(api.listMcpServers).mockResolvedValueOnce([
    { name: 'box', kind: 'http', summary: '', scope: 'global', gated: false, enabled: true, url: 'https://box.ts.net/mcp', args: [], headers: {}, can_login: true, logged_in: true }
  ]);
  vi.mocked(api.mcpLogout).mockResolvedValue(undefined);
  render(McpTools, { project, onupdate: vi.fn() });

  await fireEvent.click(await screen.findByRole('button', { name: 'Log out of box' }));

  await vi.waitFor(() => expect(api.mcpLogout).toHaveBeenCalledWith('box'));
  expect(await screen.findByRole('button', { name: 'Log in to box' })).toBeTruthy();
});

it('narrows the servers by text and by Enabled only', async () => {
  render(McpTools, { project, onupdate: vi.fn() });
  expect(await screen.findByText('box')).toBeTruthy();

  await fireEvent.input(screen.getByRole('textbox', { name: 'Search MCP servers' }), { target: { value: 'node' } });
  expect(screen.getByText('shell')).toBeTruthy();
  expect(screen.queryByText('box')).toBeNull();

  await fireEvent.input(screen.getByRole('textbox', { name: 'Search MCP servers' }), { target: { value: '' } });
  await fireEvent.click(screen.getByRole('button', { name: 'Enabled only' }));
  expect(screen.getByText('box')).toBeTruthy();
  expect(screen.queryByText('shell')).toBeNull();
  expect(screen.getByRole('button', { name: 'Enabled only' }).getAttribute('aria-pressed')).toBe('true');
});

it('does not fetch Craft apps until plugins finish loading', async () => {
  pluginStore.loaded = false;
  pluginStore.plugins = [];
  vi.mocked(api.listCraft).mockClear();
  render(McpTools, { project, onupdate: vi.fn() });
  expect(await screen.findByText('box')).toBeTruthy();
  expect(api.listCraft).not.toHaveBeenCalled();
  pluginStore.plugins = [pluginEntry('plugin.craft', true)];
  pluginStore.loaded = true;
  await vi.waitFor(() => expect(api.listCraft).toHaveBeenCalledTimes(1));
});

it('skips listCraft when plugin.craft is disabled', async () => {
  pluginStore.loaded = true;
  pluginStore.plugins = [pluginEntry('plugin.craft', false)];
  vi.mocked(api.listCraft).mockClear();
  render(McpTools, { project, onupdate: vi.fn() });
  expect(await screen.findByText('box')).toBeTruthy();
  expect(api.listCraft).not.toHaveBeenCalled();
});
