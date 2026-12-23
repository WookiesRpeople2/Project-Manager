import type {
  FileTreeDropResult,
  FileTreeRenameEvent,
  FileTreeRowDecoration,
  FileTreeRowDecorationContext,
} from '@pierre/trees'
import { FileTree as FileTreeView, useFileTree } from '@pierre/trees/react'
import { FilePlus, FolderOutput, FolderPlus, Pencil, Pin, PinOff, Trash } from 'lucide-react'
import { useEffect, useMemo, useRef, useState, type DragEvent } from 'react'

import { useCanEdit, type DocFolder, type Document } from '@/shared/api'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { useConfirm } from '@/shared/ui/confirm'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem } from '@/shared/ui/dropdown-menu'

import { useDocumentMutations, useFolderMutations } from '../api/use-document-mutations'
import { readExpandedFolders, rememberExpandedFolders } from '../model/expanded-folders'
import {
  compareLibraryPaths,
  libraryEntry,
  libraryLeafName,
  libraryParentPath,
  libraryTree,
  sameVisibleName,
  type LibraryEntry,
  type LibraryTree,
} from '../model/library-tree'

const HIDE_ROWS =
  ":host([data-no-match]) :is([data-type='item'], [data-type='context-menu-anchor']) { visibility: hidden }"

interface Props {
  projectId: string
  folders: readonly DocFolder[]
  documents: readonly Document[]
  selectedId: string | null
  report: FeedbackReport
  onOpenFolder: (folderId: string | null) => void
  onSelect: (documentId: string) => void
  onCreateDocument: (folderId: string) => void
  onCreateFolder: (parentId: string) => void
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

const expandedPaths = (tree: LibraryTree, expanded: ReadonlySet<string>) => {
  const folders = [...tree.byPath.values()].filter(({ kind }) => kind === 'folder')
  const closed = folders.filter(({ id }) => !expanded.has(id))
  return folders
    .map(({ path }) => path)
    .filter((path) => !closed.some((folder) => path.startsWith(folder.path)))
}

export const DocumentTree = ({
  projectId,
  folders,
  documents,
  selectedId,
  report,
  onOpenFolder,
  onSelect,
  onCreateDocument,
  onCreateFolder,
}: Props) => {
  const tree = useMemo(() => libraryTree(folders, documents), [folders, documents])
  const canEdit = useCanEdit(projectId)
  const documentMutations = useDocumentMutations()
  const folderMutations = useFolderMutations(projectId)
  const confirm = useConfirm()
  const actions = useRef<Actions | null>(null)
  const [initialExpanded] = useState(() => readExpandedFolders(projectId))
  const expanded = useRef(initialExpanded)
  const [hasNoMatch, setHasNoMatch] = useState(false)
  const { model } = useFileTree({
    paths: tree.paths,
    initialExpansion: 'closed',
    flattenEmptyDirectories: false,
    initialExpandedPaths: expandedPaths(tree, initialExpanded),
    composition: { contextMenu: { triggerMode: 'both' } },
    unsafeCSS: HIDE_ROWS,
    search: true,
    labels: { searchPlaceholder: 'Find a doc…', contextMenuTrigger: 'Actions' },
    sort: (left, right) => compareLibraryPaths(actions.current?.tree ?? tree, left, right),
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
        const labels = [
          ...(entry.kindLabel === 'md' ? [] : [entry.kindLabel]),
          ...(entry.pinned ? ['pinned'] : []),
        ]
        return labels.length === 0 ? null : { text: labels.join(' · ') }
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
        const entry = libraryEntry(tree, event.sourcePath)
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
          const entry = libraryEntry(tree, path)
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
    applied.current = signature
    model.resetPaths(tree.paths, { initialExpandedPaths: expandedPaths(tree, expanded.current) })
  }, [model, signature, tree])

  useEffect(
    () =>
      model.subscribe(() => {
        const isSearching = model.getSearchValue() !== ''
        setHasNoMatch(isSearching && model.getSearchMatchingPaths().length === 0)
        if (isSearching) return
        const next = new Set(expanded.current)
        for (const { kind, id, path } of actions.current?.tree.byPath.values() ?? []) {
          const item = model.getItem(path)
          if (kind !== 'folder' || item == null || !('isExpanded' in item)) continue
          if (item.isExpanded()) next.add(id)
          else next.delete(id)
        }
        expanded.current = next
        rememberExpandedFolders(projectId, next)
      }),
    [model, projectId],
  )

  const selectedPath = selectedId === null ? undefined : tree.byDocumentId.get(selectedId)

  useEffect(() => {
    if (selectedPath === undefined) return
    const ancestors: string[] = []
    let parent = libraryParentPath(selectedPath)
    while (parent !== '') {
      ancestors.push(parent)
      parent = libraryParentPath(parent)
    }
    for (const ancestor of ancestors.toReversed()) {
      const item = model.getItem(ancestor)
      if (item != null && 'expand' in item) item.expand()
    }
  }, [model, selectedPath])

  useEffect(() => {
    const path = selectedId === null ? undefined : tree.byDocumentId.get(selectedId)
    if (path === undefined) return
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
    const entry = libraryEntry(tree, droppedPath)
    if (entry == null) return
    moveEntryToRoot(entry)
  }

  if (tree.paths.length === 0) {
    return <p className="px-1 py-2 text-[0.85rem] text-muted-foreground">Empty library</p>
  }

  return (
    <div className="relative flex min-h-60 flex-1 flex-col max-[800px]:h-80 max-[800px]:flex-none">
      {hasNoMatch && (
        <output className="absolute inset-x-1 top-12 text-sm text-muted-foreground">
          No docs match.
        </output>
      )}
      <FileTreeView
        model={model}
        data-no-match={hasNoMatch ? '' : undefined}
        className="min-h-0 flex-1"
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
                const remove = async () => {
                  context.close()
                  const isConfirmed = await confirm({
                    title: `Delete “${entry.name}”?`,
                    description:
                      entry.kind === 'folder'
                        ? 'Its subfolders are deleted too. Docs inside move to the top of the library.'
                        : 'This cannot be undone.',
                    action: 'Delete',
                  })
                  if (!isConfirmed) return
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
                  <DropdownMenu open onOpenChange={(isOpen) => !isOpen && context.close()}>
                    <DropdownMenuContent
                      anchor={{ getBoundingClientRect: () => DOMRect.fromRect(context.anchorRect) }}
                      finalFocus={false}
                      data-file-tree-context-menu-root="true"
                    >
                      {entry.kind === 'folder' && (
                        <>
                          <DropdownMenuItem
                            onClick={() => {
                              context.close({ restoreFocus: false })
                              onCreateDocument(entry.id)
                            }}
                          >
                            <FilePlus />
                            New doc here
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            onClick={() => {
                              context.close({ restoreFocus: false })
                              const folder = model.getItem(entry.path)
                              if (folder != null && 'expand' in folder) folder.expand()
                              onCreateFolder(entry.id)
                            }}
                          >
                            <FolderPlus />
                            New folder here
                          </DropdownMenuItem>
                        </>
                      )}
                      <DropdownMenuItem
                        onClick={() => {
                          context.close({ restoreFocus: false })
                          model.startRenaming(item.path)
                        }}
                      >
                        <Pencil />
                        Rename
                      </DropdownMenuItem>
                      {!atRoot && (
                        <DropdownMenuItem
                          onClick={() => {
                            context.close()
                            moveEntryToRoot(entry)
                          }}
                        >
                          <FolderOutput />
                          Move to root
                        </DropdownMenuItem>
                      )}
                      {entry.kind === 'document' && (
                        <DropdownMenuItem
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
                        </DropdownMenuItem>
                      )}
                      <DropdownMenuItem variant="destructive" onClick={() => void remove()}>
                        <Trash />
                        Delete
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                )
              }
        }
      />
    </div>
  )
}
