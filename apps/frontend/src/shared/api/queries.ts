import { $api } from './client'

const inProject = (projectId: string) => ({ params: { path: { project_id: projectId } } })
const inTask = (projectId: string, taskId: string) => ({
  params: { path: { project_id: projectId, task_id: taskId } },
})

export const accountQueries = {
  currentUser: () => $api.queryOptions('get', '/api/auth/me', {}, { staleTime: Infinity }),
  github: () => $api.queryOptions('get', '/api/auth/github'),
  discord: () => $api.queryOptions('get', '/api/auth/discord'),
  connectedApps: () => $api.queryOptions('get', '/api/oauth/connections'),
}

export const projectQueries = {
  list: () => $api.queryOptions('get', '/api/projects'),
  board: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}', inProject(projectId)),
  members: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/members', inProject(projectId)),
  repos: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/repos', inProject(projectId)),
  commitCounts: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/commit-counts', inProject(projectId)),
  roadmap: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/roadmap', inProject(projectId)),
  stalledTaskAlerts: (projectId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/stalled-task-alerts',
      inProject(projectId),
    ),
  integrations: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/integrations', inProject(projectId)),
  discordGuilds: (projectId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/integrations/discord/guilds',
      inProject(projectId),
    ),
  discordChannels: (projectId: string, guildId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/integrations/discord/guilds/{guild_id}/channels',
      {
        params: { path: { project_id: projectId, guild_id: guildId } },
      },
    ),
  discordDestinations: (projectId: string, guildId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/integrations/discord/guilds/{guild_id}/destinations',
      {
        params: { path: { project_id: projectId, guild_id: guildId } },
      },
    ),
}

export const sprintQueries = {
  automation: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/sprint-automation', inProject(projectId)),
  list: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/sprints', inProject(projectId)),
  detail: (projectId: string, sprintId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/sprints/{sprint_id}', {
      params: { path: { project_id: projectId, sprint_id: sprintId } },
    }),
}

export const taskQueries = {
  watchers: (projectId: string, taskId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/tasks/{task_id}/watchers',
      inTask(projectId, taskId),
    ),
  comments: (projectId: string, taskId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/tasks/{task_id}/comments',
      inTask(projectId, taskId),
    ),
  mockups: (projectId: string, taskId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/tasks/{task_id}/mockups',
      inTask(projectId, taskId),
    ),
  commits: (projectId: string, taskId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/tasks/{task_id}/commits',
      inTask(projectId, taskId),
    ),
  documents: (projectId: string, taskId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/tasks/{task_id}/documents',
      inTask(projectId, taskId),
    ),
}

export const documentQueries = {
  all: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/documents', {
      params: { path: { project_id: projectId }, query: { all: true } },
    }),
  inFolder: (projectId: string, folderId: string | null) =>
    $api.queryOptions('get', '/api/projects/{project_id}/documents', {
      params: {
        path: { project_id: projectId },
        query: folderId === null ? {} : { folder_id: folderId },
      },
    }),
  folders: (projectId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/folders', inProject(projectId)),
  archive: (projectId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/documents/export',
      { ...inProject(projectId), parseAs: 'blob' },
      { staleTime: 0, gcTime: 0 },
    ),
  content: (projectId: string, documentId: string) =>
    $api.queryOptions(
      'get',
      '/api/projects/{project_id}/documents/{doc_id}/raw',
      {
        params: { path: { project_id: projectId, doc_id: documentId } },
        parseAs: 'text',
      },
      { staleTime: 0, gcTime: 0 },
    ),
  attachments: (projectId: string, documentId: string) =>
    $api.queryOptions('get', '/api/projects/{project_id}/documents/{doc_id}/attachments', {
      params: { path: { project_id: projectId, doc_id: documentId } },
    }),
}
