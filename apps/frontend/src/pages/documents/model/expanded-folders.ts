const storageKey = (projectId: string) => `pm_expanded_folders:${projectId}`

export const readExpandedFolders = (projectId: string): ReadonlySet<string> =>
  new Set(localStorage.getItem(storageKey(projectId))?.split(','))

export const rememberExpandedFolders = (projectId: string, folderIds: ReadonlySet<string>) =>
  localStorage.setItem(storageKey(projectId), [...folderIds].join(','))
