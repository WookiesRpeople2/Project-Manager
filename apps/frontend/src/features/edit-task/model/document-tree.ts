import type { DocFolder, Document } from '@/shared/api'

export interface DocumentFolder {
  id: string | null
  name: string
  path: string
  folders: DocumentFolder[]
  documents: Document[]
}

const byName = (left: { name: string }, right: { name: string }) =>
  left.name.localeCompare(right.name)

export const documentTree = (
  folders: readonly DocFolder[],
  documents: readonly Document[],
  search = '',
): DocumentFolder => {
  const query = search.trim().toLowerCase()
  const isMatch = ({ name }: { name: string }) => name.toLowerCase().includes(query)

  const build = (
    { id, name, path }: Pick<DocumentFolder, 'id' | 'name' | 'path'>,
    showsAll: boolean,
  ): DocumentFolder => ({
    id,
    name,
    path,
    folders: folders
      .filter(({ parent_id }) => parent_id === id)
      .toSorted(byName)
      .map((folder) =>
        build(
          {
            id: folder.id,
            name: folder.name,
            path: path === '' ? folder.name : `${path} / ${folder.name}`,
          },
          showsAll || isMatch(folder),
        ),
      )
      .filter((folder) => folder.folders.length > 0 || folder.documents.length > 0),
    documents: documents
      .filter((document) => document.folder_id === id && (showsAll || isMatch(document)))
      .toSorted(byName),
  })

  return build({ id: null, name: '', path: '' }, query === '')
}

export const folderPaths = ({ path, folders, documents }: DocumentFolder): Map<string, string> =>
  new Map([
    ...documents.map(({ id }) => [id, path] as const),
    ...folders.flatMap((folder) => [...folderPaths(folder)]),
  ])
