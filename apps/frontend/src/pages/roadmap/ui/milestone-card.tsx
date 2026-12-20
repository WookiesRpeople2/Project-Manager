import { useSortable } from '@dnd-kit/sortable'
import { CSS } from '@dnd-kit/utilities'
import { cn } from 'cn'
import type { ReactNode } from 'react'

import type { RoadmapItem } from '@/shared/api'
import { formatRange } from '@/shared/lib/date-range'
import { Button } from '@/shared/ui/button'

import { MilestoneHeading } from './milestone-heading'

interface Props {
  item: RoadmapItem
  canEdit: boolean
  sprintName: string | undefined
  editForm: ReactNode
  onEdit: () => void
  onRemove: () => void
}

export const MilestoneCard = ({ item, canEdit, sprintName, editForm, onEdit, onRemove }: Props) => {
  const isEditing = editForm !== null
  const isDraggable = canEdit && !isEditing
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: item.id,
    disabled: !isDraggable,
  })

  return (
    <article
      ref={setNodeRef}
      {...(isDraggable ? attributes : {})}
      {...(isDraggable ? listeners : {})}
      style={{
        transform: CSS.Transform.toString(transform),
        transition,
        borderColor: `${item.color}55`,
      }}
      className={cn(
        'relative grid gap-[0.55rem] overflow-hidden rounded-[7px] border bg-background py-[0.85rem] pr-[0.9rem] pl-4',
        isDraggable ? 'cursor-grab touch-none hover:-translate-y-px' : 'cursor-default',
        isDragging && 'cursor-grabbing opacity-35',
      )}
    >
      <div className="absolute inset-y-0 left-0 w-[3px]" style={{ background: item.color }} />
      {editForm ?? (
        <>
          <MilestoneHeading item={item} />
          {item.description !== '' && (
            <p className="text-[0.88rem] whitespace-pre-wrap text-muted-foreground">
              {item.description}
            </p>
          )}
          <div className="flex flex-wrap gap-x-[0.8rem] gap-y-[0.45rem] font-mono text-[0.78rem] text-muted-foreground empty:hidden">
            {(item.starts_on !== null || item.ends_on !== null) && (
              <span>{formatRange(item.starts_on, item.ends_on)}</span>
            )}
            {sprintName !== undefined && <span>Sprint · {sprintName}</span>}
          </div>
          {canEdit && (
            <div
              className="flex flex-wrap gap-[0.45rem]"
              onPointerDown={(event) => event.stopPropagation()}
            >
              <Button variant="outline" onClick={onEdit}>
                Edit
              </Button>
              <Button variant="destructive" onClick={onRemove}>
                Delete
              </Button>
            </div>
          )}
        </>
      )}
    </article>
  )
}
