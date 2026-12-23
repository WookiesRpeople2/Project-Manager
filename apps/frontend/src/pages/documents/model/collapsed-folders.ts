const storageKey = (projectId: string) => `pm_collapsed_folders:${projectId}`

export const readCollapsedFolders = (projectId: string): ReadonlySet<string> =>
  new Set(localStorage.getItem(storageKey(projectId))?.split(','))

export const rememberCollapsedFolders = (projectId: string, folderIds: ReadonlySet<string>) =>
  localStorage.setItem(storageKey(projectId), [...folderIds].join(','))
