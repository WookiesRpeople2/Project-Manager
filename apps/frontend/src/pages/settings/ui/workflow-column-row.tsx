import { ArrowDown, ArrowUp, Trash2 } from 'lucide-react'
import { useState, type Ref } from 'react'

import type { BoardColumn } from '@/shared/api'
import { pluralize } from '@/shared/lib/pluralize'
import { Badge } from '@/shared/ui/badge'
import { Button } from '@/shared/ui/button'
import { Input } from '@/shared/ui/input'

import { COLUMN_NAME_MAX } from '../model/workflow'

interface Props {
  ref: Ref<HTMLLIElement>
  column: BoardColumn
  index: number
  taskCount: number
  columnCount: number
  onRename: (name: string) => Promise<boolean>
  onMove: (offset: -1 | 1) => void
  onDelete: () => void
}

const deleteLabel = (
  { name, is_done }: BoardColumn,
  taskCount: number,
  isOnly: boolean,
): string => {
  if (isOnly) return `Can't delete ${name}: the board needs at least one column`
  if (is_done) return `Can't delete ${name}: choose another done column first`
  if (taskCount > 0) return `Can't delete ${name}: move its ${pluralize(taskCount, 'task')} first`
  return `Delete ${name}`
}

export const WorkflowColumnRow = ({
  ref,
  column,
  index,
  taskCount,
  columnCount,
  onRename,
  onMove,
  onDelete,
}: Props) => {
  const [draft, setDraft] = useState(column.name)
  const [syncedName, setSyncedName] = useState(column.name)
  if (syncedName !== column.name) {
    setSyncedName(column.name)
    setDraft(column.name)
  }

  const commit = async () => {
    const name = draft.trim()
    if (name === column.name) return setDraft(column.name)
    const saved = await onRename(name)
    if (!saved) setDraft(column.name)
  }

  const isOnly = columnCount === 1
  const isLast = index === columnCount - 1
  const canDelete = !isOnly && !column.is_done && taskCount === 0
  const deleteHint = deleteLabel(column, taskCount, isOnly)

  return (
    <li
      ref={ref}
      data-column-id={column.id}
      className="grid grid-cols-[1.5rem_minmax(0,1fr)_auto] items-center gap-2 rounded-md border border-border bg-background py-[0.4rem] pr-[0.4rem] pl-[0.6rem]"
    >
      <span className="text-center font-mono text-[0.72rem] text-muted-foreground tabular-nums">
        {index + 1}
      </span>
      <div className="flex min-w-0 items-center gap-2">
        <Input
          aria-label={`Rename ${column.name}`}
          value={draft}
          maxLength={COLUMN_NAME_MAX}
          className="border-transparent bg-transparent px-[0.45rem] py-[0.35rem] font-semibold hover:border-border focus-visible:bg-card"
          onChange={(event) => setDraft(event.target.value)}
          onBlur={() => void commit()}
          onKeyDown={(event) => {
            const input = event.currentTarget
            if (event.key === 'Enter') input.blur()
            if (event.key === 'Escape') {
              setDraft(column.name)
              requestAnimationFrame(() => input.blur())
            }
          }}
        />
        {column.is_done && <Badge title="Stalled-task alerts skip this column">done</Badge>}
        <span className="hidden shrink-0 text-xs text-muted-foreground tabular-nums sm:inline">
          {pluralize(taskCount, 'task')}
        </span>
      </div>
      <div className="flex items-center gap-[0.15rem]">
        <Button
          variant="ghost"
          size="sm"
          aria-label={`Move ${column.name} earlier`}
          data-move="up"
          disabled={index === 0}
          onClick={() => onMove(-1)}
        >
          <ArrowUp />
        </Button>
        <Button
          variant="ghost"
          size="sm"
          aria-label={`Move ${column.name} later`}
          data-move="down"
          disabled={isLast}
          onClick={() => onMove(1)}
        >
          <ArrowDown />
        </Button>
        <Button
          variant="ghost"
          size="sm"
          aria-label={deleteHint}
          title={deleteHint}
          disabled={!canDelete}
          focusableWhenDisabled
          className="hover:text-destructive aria-disabled:cursor-not-allowed aria-disabled:opacity-50 aria-disabled:hover:bg-transparent aria-disabled:hover:text-muted-foreground"
          onClick={onDelete}
        >
          <Trash2 />
        </Button>
      </div>
    </li>
  )
}
