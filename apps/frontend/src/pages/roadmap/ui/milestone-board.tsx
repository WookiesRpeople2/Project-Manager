import {
  closestCorners,
  DndContext,
  DragOverlay,
  PointerSensor,
  useSensor,
  useSensors,
  type DragEndEvent,
} from '@dnd-kit/core'
import { useMemo, useState } from 'react'

import { useCanEdit, type RoadmapItem, type SprintDetail } from '@/shared/api'
import { byPosition } from '@/shared/lib/ordering'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { useConfirm } from '@/shared/ui/confirm'

import { useMilestones } from '../api/use-milestones'
import { STATUSES } from '../model/milestone'
import { resolveMilestoneDrop } from '../model/milestone-drop'
import { EditMilestoneForm } from './edit-milestone-form'
import { MilestoneCard } from './milestone-card'
import { MilestoneColumn } from './milestone-column'
import { MilestoneHeading } from './milestone-heading'

const ACTIVATION = { activationConstraint: { distance: 6 } }

interface Props {
  projectId: string
  items: readonly RoadmapItem[]
  sprints: readonly SprintDetail[]
  report: FeedbackReport
}

export const MilestoneBoard = ({ projectId, items, sprints, report }: Props) => {
  const sensors = useSensors(useSensor(PointerSensor, ACTIVATION))
  const confirm = useConfirm()
  const canEdit = useCanEdit(projectId)
  const { move, remove } = useMilestones(projectId, report.failure)
  const [editingId, setEditingId] = useState<string | null>(null)
  const [activeId, setActiveId] = useState<string | null>(null)
  const activeItem = items.find(({ id }) => id === activeId)

  const byStatus = useMemo(
    () => Map.groupBy(items.toSorted(byPosition), ({ status }) => status),
    [items],
  )
  const sprintNames = useMemo(() => new Map(sprints.map(({ id, name }) => [id, name])), [sprints])

  const endDrag = ({ active, over }: DragEndEvent) => {
    setActiveId(null)
    const item = items.find(({ id }) => id === active.id)
    if (item === undefined) return
    const target = resolveMilestoneDrop(item, over, items, byStatus)
    if (target !== null) void move(item.id, target)
  }

  const removeItem = async (itemId: string) => {
    if (!(await confirm({ title: 'Delete this roadmap item?', action: 'Delete' }))) return
    report.clear()
    try {
      await remove.mutateAsync({ params: { path: { project_id: projectId, item_id: itemId } } })
      report.success('Deleted')
    } catch (error) {
      report.failure(error)
    }
  }

  const renderItem = (item: RoadmapItem) => (
    <MilestoneCard
      key={item.id}
      item={item}
      canEdit={canEdit}
      sprintName={item.sprint_id === null ? undefined : sprintNames.get(item.sprint_id)}
      onEdit={() => setEditingId(item.id)}
      onRemove={() => void removeItem(item.id)}
      editForm={
        item.id === editingId ? (
          <EditMilestoneForm
            projectId={projectId}
            item={item}
            sprints={sprints}
            report={report}
            onClose={() => setEditingId(null)}
          />
        ) : null
      }
    />
  )

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={closestCorners}
      onDragStart={({ active }) => setActiveId(String(active.id))}
      onDragCancel={() => setActiveId(null)}
      onDragEnd={endDrag}
    >
      <section className="grid grid-cols-3 items-start gap-[0.9rem] max-[800px]:grid-cols-1">
        {STATUSES.map((status) => (
          <MilestoneColumn
            key={status}
            status={status}
            items={byStatus.get(status) ?? []}
            renderItem={renderItem}
          />
        ))}
      </section>
      <DragOverlay>
        {activeItem && (
          <article
            className="relative w-[min(280px,80vw)] cursor-grabbing overflow-hidden rounded-[7px] border bg-background py-[0.85rem] pr-[0.9rem] pl-4 shadow-panel"
            style={{ borderColor: `${activeItem.color}55` }}
          >
            <div
              className="absolute inset-y-0 left-0 w-[3px]"
              style={{ background: activeItem.color }}
            />
            <MilestoneHeading item={activeItem} />
          </article>
        )}
      </DragOverlay>
    </DndContext>
  )
}
