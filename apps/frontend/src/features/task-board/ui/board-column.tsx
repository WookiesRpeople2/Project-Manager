import { useDroppable } from '@dnd-kit/core'
import { SortableContext, verticalListSortingStrategy } from '@dnd-kit/sortable'
import { cn } from 'cn'
import { Fragment, type ReactNode } from 'react'

import type { BoardColumn as Column, Task } from '@/shared/api'
import { Button } from '@/shared/ui/button'

import { columnDropId } from '../model/drop-target'

interface Props {
  column: Column
  tasks: readonly Task[]
  dropIndex?: number | null
  dropHeight?: number | null
  activeId?: string | null
  renderTask: (task: Task) => ReactNode
  onAddTask?: () => void
}

export const BoardColumn = ({
  column,
  tasks,
  dropIndex = null,
  dropHeight = null,
  activeId = null,
  renderTask,
  onAddTask,
}: Props) => {
  const { setNodeRef, isOver } = useDroppable({ id: columnDropId(column.id) })
  const restingTasks = activeId === null ? tasks : tasks.filter(({ id }) => id !== activeId)
  const activeTask = activeId === null ? undefined : tasks.find(({ id }) => id === activeId)
  const showDrop = dropIndex !== null

  return (
    <section
      ref={setNodeRef}
      className={cn(
        'flex max-h-[calc(100dvh-10.5rem)] w-[min(20rem,calc(100vw-3rem))] shrink-0 snap-start flex-col rounded-md border border-border bg-card transition-colors duration-100 md:w-auto md:min-w-0 md:flex-1 md:shrink',
        (isOver || showDrop) && 'border-brand',
      )}
    >
      <header className="flex items-center justify-between gap-2 px-[0.9rem] pt-[0.85rem] pb-[0.3rem]">
        <h2
          title={column.name}
          className="min-w-0 truncate text-[0.72rem] tracking-[0.1em] text-muted-foreground uppercase"
        >
          {column.name}
        </h2>
        <span className="min-w-[1.3rem] shrink-0 rounded-md bg-secondary px-[0.35rem] py-[0.08rem] text-center font-mono text-[0.72rem] font-bold text-muted-foreground">
          {tasks.length}
        </span>
      </header>
      <div className="scrollbar-none grid min-h-[180px] flex-1 content-start gap-2 overflow-x-hidden overflow-y-auto p-2">
        <SortableContext items={tasks.map(({ id }) => id)} strategy={verticalListSortingStrategy}>
          {restingTasks.map((task, index) => (
            <Fragment key={task.id}>
              {dropIndex === index && <DropSlot height={dropHeight} />}
              {renderTask(task)}
            </Fragment>
          ))}
          {dropIndex === restingTasks.length && <DropSlot height={dropHeight} />}
          {activeTask && (
            <div className="pointer-events-none h-0 overflow-hidden opacity-0">
              {renderTask(activeTask)}
            </div>
          )}
        </SortableContext>
      </div>
      {onAddTask && (
        <div className="mt-auto shrink-0 border-t border-border p-2">
          <Button variant="outline" className="w-full" onClick={onAddTask}>
            + New task
          </Button>
        </div>
      )}
    </section>
  )
}

const DropSlot = ({ height }: { height: number | null }) => (
  <div
    className="rounded-md border border-dashed border-brand/50 bg-brand-soft"
    style={{ height: height ?? 72 }}
  />
)
