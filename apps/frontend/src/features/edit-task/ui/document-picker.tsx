import { ChevronRight, Folder } from 'lucide-react'
import { useState } from 'react'

import type { DocFolder, Document } from '@/shared/api'
import { Checkbox } from '@/shared/ui/checkbox'
import { Input } from '@/shared/ui/input'

import { documentTree, type DocumentFolder } from '../model/document-tree'

const ROW = 'flex items-center gap-2 rounded-sm px-2 py-1.5 hover:bg-accent'

interface Selection {
  linkedIds: ReadonlySet<string>
  onToggle: (documentId: string, isLinked: boolean) => void
}

interface Props extends Selection {
  folders: readonly DocFolder[]
  documents: readonly Document[]
}

export const DocumentPicker = ({ folders, documents, ...selection }: Props) => {
  const [search, setSearch] = useState('')
  const tree = documentTree(folders, documents, search)
  const isEmpty = tree.folders.length === 0 && tree.documents.length === 0

  return (
    <>
      <div className="border-b border-border p-2">
        <Input
          type="search"
          aria-label="Search docs"
          placeholder="Search docs and folders…"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
      </div>
      <div key={search} className="h-80 min-h-0 overflow-y-auto p-2 text-sm">
        {isEmpty ? (
          <p className="px-2 py-1.5 text-muted-foreground">No docs match.</p>
        ) : (
          <FolderContents folder={tree} {...selection} />
        )}
      </div>
    </>
  )
}

const FolderContents = ({
  folder,
  linkedIds,
  onToggle,
}: Selection & { folder: DocumentFolder }) => (
  <ul>
    {folder.folders.map((child) => (
      <li key={child.id}>
        <details open>
          <summary
            className={`${ROW} cursor-pointer list-none font-semibold outline-none focus-visible:ring-2 focus-visible:ring-ring`}
          >
            <ChevronRight
              aria-hidden="true"
              className="size-4 shrink-0 text-muted-foreground [[open]>summary>&]:rotate-90"
            />
            <Folder aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
            <span className="min-w-0 truncate" title={child.name}>
              {child.name}
            </span>
          </summary>
          <div className="ml-4 border-l border-border pl-2">
            <FolderContents folder={child} linkedIds={linkedIds} onToggle={onToggle} />
          </div>
        </details>
      </li>
    ))}
    {folder.documents.map((document) => (
      <li key={document.id}>
        <label className={`${ROW} cursor-pointer`}>
          <Checkbox
            checked={linkedIds.has(document.id)}
            onCheckedChange={(isLinked) => onToggle(document.id, isLinked)}
          />
          <span className="min-w-0 flex-1 truncate" title={document.name}>
            {document.name}
          </span>
          <small className="text-muted-foreground">{document.kind}</small>
        </label>
      </li>
    ))}
  </ul>
)
