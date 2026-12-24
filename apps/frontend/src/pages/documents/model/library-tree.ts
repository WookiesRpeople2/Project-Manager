import type { DocFolder, Document } from '@/shared/api'

const encodeSegment = (name: string) =>
  name.replaceAll('/', '∕').replaceAll('\\', '∖').trim() || 'untitled'

export interface LibraryFolderEntry {
  kind: 'folder'
  id: string
  name: string
  parentId: string | null
  path: string
}

export interface LibraryDocumentEntry {
  kind: 'document'
  id: string
  name: string
  folderId: string | null
  path: string
  pinned: boolean
  kindLabel: string
}

export type LibraryEntry = LibraryFolderEntry | LibraryDocumentEntry

export interface LibraryTree {
  paths: readonly string[]
  byPath: ReadonlyMap<string, LibraryEntry>
  byDocumentId: ReadonlyMap<string, string>
}

const claim = (used: Set<string>, name: string, id: string) => {
  const base = encodeSegment(name)
  const segment = used.has(base) ? `${base} (${id.slice(0, 8)})` : base
  used.add(segment)
  return segment
}

export const libraryTree = (
  folders: readonly DocFolder[],
  documents: readonly Document[],
): LibraryTree => {
  const byParent = new Map<string | null, DocFolder[]>()
  for (const folder of folders) {
    const siblings = byParent.get(folder.parent_id) ?? []
    siblings.push(folder)
    byParent.set(folder.parent_id, siblings)
  }
  for (const siblings of byParent.values())
    siblings.sort((left, right) => left.name.localeCompare(right.name))

  const byPath = new Map<string, LibraryEntry>()
  const byDocumentId = new Map<string, string>()
  const paths: string[] = []

  const walk = (parentId: string | null, prefix: string) => {
    const used = new Set<string>()
    const childFolders = byParent.get(parentId) ?? []
    const childDocuments = documents
      .filter((document) => document.folder_id === parentId)
      .toSorted(
        (left, right) =>
          Number(right.pinned) - Number(left.pinned) || left.name.localeCompare(right.name),
      )
    const folderSegments = new Map(
      childFolders.map((folder) => [folder.id, claim(used, folder.name, folder.id)]),
    )
    const documentSegments = new Map(
      childDocuments.map((document) => [document.id, claim(used, document.name, document.id)]),
    )

    for (const folder of childFolders) {
      const segment = folderSegments.get(folder.id)
      if (segment === undefined) continue
      const path = `${prefix}${segment}/`
      byPath.set(path, {
        kind: 'folder',
        id: folder.id,
        name: folder.name,
        parentId,
        path,
      })
      paths.push(path)
      walk(folder.id, path)
    }

    for (const document of childDocuments) {
      const segment = documentSegments.get(document.id)
      if (segment === undefined) continue
      const path = `${prefix}${segment}`
      byPath.set(path, {
        kind: 'document',
        id: document.id,
        name: document.name,
        folderId: document.folder_id,
        path,
        pinned: document.pinned,
        kindLabel: document.kind,
      })
      byDocumentId.set(document.id, path)
      paths.push(path)
    }
  }

  walk(null, '')
  return { paths, byPath, byDocumentId }
}

export const libraryEntry = ({ byPath }: LibraryTree, path: string): LibraryEntry | undefined =>
  byPath.get(path) ?? byPath.get(`${path}/`)

interface SortablePath {
  segments: readonly string[]
  isDirectory: boolean
}

export const compareLibraryPaths = (
  { byPath }: LibraryTree,
  left: SortablePath,
  right: SortablePath,
): number => {
  const depth = left.segments.findIndex((segment, index) => segment !== right.segments[index])
  if (depth === -1 || depth >= right.segments.length)
    return left.segments.length - right.segments.length

  const rank = ({ segments, isDirectory }: SortablePath) => {
    if (isDirectory || depth < segments.length - 1) return 0
    const entry = byPath.get(segments.join('/'))
    return entry?.kind === 'document' && entry.pinned ? 1 : 2
  }
  return (
    rank(left) - rank(right) ||
    (left.segments[depth] ?? '').localeCompare(right.segments[depth] ?? '')
  )
}

export const libraryParentPath = (path: string) => {
  const trimmed = path.endsWith('/') ? path.slice(0, -1) : path
  const slash = trimmed.lastIndexOf('/')
  return slash < 0 ? '' : `${trimmed.slice(0, slash)}/`
}

export const libraryLeafName = (path: string) => {
  const trimmed = path.endsWith('/') ? path.slice(0, -1) : path
  const slash = trimmed.lastIndexOf('/')
  return slash < 0 ? trimmed : trimmed.slice(slash + 1)
}

export const sameVisibleName = (name: string, id: string, leaf: string) => {
  const encoded = encodeSegment(name)
  return leaf === encoded || leaf === `${encoded} (${id.slice(0, 8)})`
}
