import type {
  FileTreeDropResult,
  FileTreeRenameEvent,
  FileTreeRowDecoration,
  FileTreeRowDecorationContext,
  FileTreeSortEntry,
} from '@pierre/trees'
import { FileTree as FileTreeView, useFileTree } from '@pierre/trees/react'
import { FolderOutput, Pencil, Pin, PinOff, Trash } from 'lucide-react'
import { useEffect, useMemo, useRef, type DragEvent } from 'react'

import { useCanEdit, type DocFolder, type Document } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'

import { useDocumentMutations, useFolderMutations } from '../api/use-document-mutations'
import {
  libraryLeafName,
  libraryParentPath,
  libraryTree,
  sameVisibleName,
  type LibraryEntry,
  type LibraryTree,
} from '../model/library-tree'

const MENU =
  'grid min-w-[160px] rounded-md border border-border bg-popover p-1 text-popover-foreground shadow-panel'
const MENU_ITEM =
  'flex items-center gap-1.5 rounded-sm px-[0.65rem] py-2 text-left font-semibold hover:bg-accent'

interface Props {
  projectId: string
  folders: readonly DocFolder[]
  documents: readonly Document[]
  selectedId: string | null
  report: FeedbackReport
  onOpenFolder: (folderId: string | null) => void
  onSelect: (documentId: string) => void
}

interface Actions {
  tree: LibraryTree
  select: (paths: readonly string[]) => void
  rename: (event: FileTreeRenameEvent) => void
  drop: (event: FileTreeDropResult) => void
  fail: (message: string) => void
  decorate: (context: FileTreeRowDecorationContext) => FileTreeRowDecoration | null
  restore: () => void
}

const rank = (entry: LibraryEntry | undefined, isDirectory: boolean) => {
  if (isDirectory) return 0
  if (entry?.kind === 'document' && entry.pinned) return 1
  return 2
}

export const DocumentTree = ({
  projectId,
  folders,
  documents,
  selectedId,
  report,
  onOpenFolder,
  onSelect,
}: Props) => {
  const tree = useMemo(() => libraryTree(folders, documents), [folders, documents])
  const canEdit = useCanEdit(projectId)
  const documentMutations = useDocumentMutations()
  const folderMutations = useFolderMutations(projectId)
  const actions = useRef<Actions | null>(null)
  const { model } = useFileTree({
    paths: tree.paths,
    initialExpansion: 'open',
    search: true,
    labels: { searchPlaceholder: 'Find a doc…' },
    sort: (left: FileTreeSortEntry, right: FileTreeSortEntry) => {
      const current = actions.current?.tree
      const leftEntry = current?.byPath.get(left.path)
      const rightEntry = current?.byPath.get(right.path)
      return (
        rank(leftEntry, left.isDirectory) - rank(rightEntry, right.isDirectory) ||
        left.basename.localeCompare(right.basename)
      )
    },
    dragAndDrop: canEdit && {
      onDropComplete: (event) => actions.current?.drop(event),
      onDropError: (message) => actions.current?.fail(message),
    },
    renaming: canEdit && {
      onRename: (event) => actions.current?.rename(event),
      onError: (message) => actions.current?.fail(message),
    },
    onSelectionChange: (paths) => actions.current?.select(paths),
    renderRowDecoration: (context) => actions.current?.decorate(context) ?? null,
  })

  useEffect(() => {
    const restore = () => model.resetPaths(tree.paths)

    const parentIdFor = (directoryPath: string | null) => {
      if (directoryPath == null || directoryPath === '') return null
      const entry = tree.byPath.get(directoryPath)
      return entry?.kind === 'folder' ? entry.id : undefined
    }

    actions.current = {
      tree,
      restore,
      fail: (message) => report.failure(new Error(message)),
      decorate: ({ item }) => {
        const entry = actions.current?.tree.byPath.get(item.path)
        if (entry?.kind !== 'document') return null
        return { text: entry.pinned ? `${entry.kindLabel} · pinned` : entry.kindLabel }
      },
      select: (paths) => {
        const path = paths.at(-1)
        if (path == null) return
        const entry = actions.current?.tree.byPath.get(path)
        if (entry == null) return
        if (entry.kind === 'document') {
          onSelect(entry.id)
          onOpenFolder(entry.folderId)
          return
        }
        onOpenFolder(entry.id)
      },
      rename: (event) => {
        const entry = actions.current?.tree.byPath.get(event.sourcePath)
        if (entry == null) return
        const name = libraryLeafName(event.destinationPath).trim()
        if (name === '') {
          report.failure(new Error('Name is required'))
          restore()
          return
        }
        const nextParentPath = libraryParentPath(event.destinationPath)
        const parentEntry =
          nextParentPath === '' ? null : actions.current?.tree.byPath.get(nextParentPath)
        if (nextParentPath !== '' && parentEntry?.kind !== 'folder') {
          report.failure(new Error('That folder does not exist'))
          restore()
          return
        }
        const nextParentId = parentEntry?.kind === 'folder' ? parentEntry.id : null
        const nameChanged = !sameVisibleName(entry.name, entry.id, name)
        const parentChanged =
          entry.kind === 'folder'
            ? entry.parentId !== nextParentId
            : entry.folderId !== nextParentId
        if (!nameChanged && !parentChanged) return
        report.clear()
        const onError = (error: unknown) => {
          restore()
          report.failure(error)
        }
        if (entry.kind === 'folder') {
          folderMutations.update.mutate(
            {
              params: { path: { project_id: projectId, folder_id: entry.id } },
              body: {
                ...(nameChanged ? { name } : {}),
                ...(parentChanged ? { parent_id: nextParentId } : {}),
              },
            },
            { onError },
          )
          return
        }
        documentMutations.update.mutate(
          {
            params: { path: { project_id: projectId, doc_id: entry.id } },
            body: {
              ...(nameChanged ? { name } : {}),
              ...(parentChanged ? { folder_id: nextParentId } : {}),
            },
          },
          { onError },
        )
      },
      drop: (event) => {
        const nextParentId = parentIdFor(event.target.directoryPath)
        if (nextParentId === undefined) {
          report.failure(new Error('That folder does not exist'))
          restore()
          return
        }
        report.clear()
        const onError = (error: unknown) => {
          restore()
          report.failure(error)
        }
        for (const path of event.draggedPaths) {
          const entry = actions.current?.tree.byPath.get(path)
          if (entry == null) continue
          if (entry.kind === 'folder') {
            if (entry.parentId === nextParentId) continue
            folderMutations.update.mutate(
              {
                params: { path: { project_id: projectId, folder_id: entry.id } },
                body: { parent_id: nextParentId },
              },
              { onError },
            )
            continue
          }
          if (entry.folderId === nextParentId) continue
          documentMutations.update.mutate(
            {
              params: { path: { project_id: projectId, doc_id: entry.id } },
              body: { folder_id: nextParentId },
            },
            { onError },
          )
        }
      },
    }
  }, [documentMutations, folderMutations, model, onOpenFolder, onSelect, projectId, report, tree])

  const signature = tree.paths
    .map((path) => {
      const entry = tree.byPath.get(path)
      return entry?.kind === 'document' ? `${path}:${String(entry.pinned)}` : path
    })
    .join('\0')
  const applied = useRef<string | null>(null)

  useEffect(() => {
    if (applied.current === null) {
      applied.current = signature
      return
    }
    if (applied.current === signature) return
    const expanded = tree.paths.filter((path) => {
      const item = model.getItem(path)
      return item != null && 'isExpanded' in item && item.isExpanded()
    })
    applied.current = signature
    model.resetPaths(tree.paths, { initialExpandedPaths: expanded })
  }, [model, signature, tree])

  useEffect(() => {
    if (selectedId == null) return
    const path = tree.byDocumentId.get(selectedId)
    if (path == null) return
    const ancestors: string[] = []
    let parent = libraryParentPath(path)
    while (parent !== '') {
      ancestors.push(parent)
      parent = libraryParentPath(parent)
    }
    for (const ancestor of ancestors.toReversed()) {
      const item = model.getItem(ancestor)
      if (item != null && 'expand' in item) item.expand()
    }
    const selected = model.getSelectedPaths()
    if (selected.length === 1 && selected[0] === path) return
    for (const current of selected) model.getItem(current)?.deselect()
    model.getItem(path)?.select()
  }, [model, selectedId, tree])

  const moveEntryToRoot = (entry: LibraryEntry) => {
    const atRoot = entry.kind === 'folder' ? entry.parentId === null : entry.folderId === null
    if (atRoot) return
    report.clear()
    const onError = report.failure
    if (entry.kind === 'folder') {
      folderMutations.update.mutate(
        {
          params: { path: { project_id: projectId, folder_id: entry.id } },
          body: { parent_id: null },
        },
        { onError },
      )
      return
    }
    documentMutations.update.mutate(
      {
        params: { path: { project_id: projectId, doc_id: entry.id } },
        body: { folder_id: null },
      },
      { onError },
    )
  }

  const dropOnEmptySpace = (event: DragEvent<HTMLElement>) => {
    const droppedPath = event.dataTransfer.getData('text/plain')
    if (droppedPath === '') return
    const hit = event.currentTarget.shadowRoot?.elementFromPoint(event.clientX, event.clientY)
    if (hit instanceof Element && hit.closest('[data-type="item"]') != null) return
    const entry =
      tree.byPath.get(droppedPath) ??
      tree.byPath.get(droppedPath.endsWith('/') ? droppedPath : `${droppedPath}/`)
    if (entry == null) return
    moveEntryToRoot(entry)
  }

  if (tree.paths.length === 0) {
    return <p className="px-1 py-2 text-[0.85rem] text-muted-foreground">Empty library</p>
  }

  return (
    <FileTreeView
      model={model}
      className="h-[calc(100dvh-16rem)] min-h-60"
      style={{
        '--trees-bg-override': 'transparent',
        '--trees-fg-override': 'var(--foreground)',
        '--trees-fg-muted-override': 'var(--muted-foreground)',
        '--trees-accent-override': 'var(--brand)',
        '--trees-selected-bg-override': 'var(--brand-soft)',
        '--trees-selected-fg-override': 'var(--foreground)',
        '--trees-border-color-override': 'var(--border)',
        '--trees-font-family-override': 'var(--font-sans)',
        '--trees-focus-ring-color-override': 'var(--brand)',
        '--trees-search-bg-override': 'var(--background)',
        '--trees-search-fg-override': 'var(--foreground)',
        '--trees-input-bg-override': 'var(--background)',
        '--trees-padding-inline-override': '0px',
        '--trees-item-margin-x-override': '0px',
        '--trees-border-radius-override': 'var(--radius)',
      }}
      onDragOver={(event) => {
        if (event.dataTransfer.types.includes('text/plain')) event.preventDefault()
      }}
      onDrop={canEdit ? dropOnEmptySpace : undefined}
      renderContextMenu={
        !canEdit
          ? undefined
          : (item, context) => {
              const entry = tree.byPath.get(item.path)
              if (entry == null) return null
              const atRoot =
                entry.kind === 'folder' ? entry.parentId === null : entry.folderId === null
              const remove = () => {
                context.close()
                report.clear()
                const onError = report.failure
                if (entry.kind === 'folder') {
                  folderMutations.remove.mutate(
                    { params: { path: { project_id: projectId, folder_id: entry.id } } },
                    { onError },
                  )
                  return
                }
                documentMutations.remove.mutate(
                  { params: { path: { project_id: projectId, doc_id: entry.id } } },
                  { onError },
                )
              }
              return (
                <div className={MENU} data-file-tree-context-menu-root="true">
                  <button
                    type="button"
                    className={MENU_ITEM}
                    onClick={() => {
                      context.close({ restoreFocus: false })
                      model.startRenaming(item.path)
                    }}
                  >
                    <Pencil />
                    Rename
                  </button>
                  {!atRoot && (
                    <button
                      type="button"
                      className={MENU_ITEM}
                      onClick={() => {
                        context.close()
                        moveEntryToRoot(entry)
                      }}
                    >
                      <FolderOutput />
                      Move to root
                    </button>
                  )}
                  {entry.kind === 'document' && (
                    <button
                      type="button"
                      className={MENU_ITEM}
                      onClick={() => {
                        context.close()
                        report.clear()
                        documentMutations.togglePin.mutate(
                          { params: { path: { project_id: projectId, doc_id: entry.id } } },
                          { onError: report.failure },
                        )
                      }}
                    >
                      {entry.pinned ? <PinOff /> : <Pin />}
                      {entry.pinned ? 'Unpin' : 'Pin'}
                    </button>
                  )}
                  <button
                    type="button"
                    className={`${MENU_ITEM} text-destructive`}
                    onClick={remove}
                  >
                    <Trash />
                    Delete
                  </button>
                </div>
              )
            }
      }
    />
  )
}
