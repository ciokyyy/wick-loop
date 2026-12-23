export const appPath = (pluginId: string) => `/apps/${pluginId}`;

export const appSessionPath = (pluginId: string, sessionId: string) => `/apps/${pluginId}/s/${sessionId}`;

export const appSettingsPath = (pluginId: string, tab: string = 'general') => `/apps/${pluginId}/settings/${tab}`;
