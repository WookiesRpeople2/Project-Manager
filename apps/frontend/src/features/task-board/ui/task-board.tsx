import {
  closestCorners,
  DndContext,
  DragOverlay,
  MouseSensor,
  pointerWithin,
  TouchSensor,
  useSensor,
  useSensors,
  type CollisionDetection,
  type DragEndEvent,
  type DragOverEvent,
  type DragStartEvent,
} from '@dnd-kit/core'
import { cn } from 'cn'
import { useMemo, useRef, useState } from 'react'

import type { ProjectBoard, Task } from '@/shared/api'
import { byPosition, isSamePosition } from '@/shared/lib/ordering'

import {
  applyMove,
  moveFromTarget,
  resolveDropTarget,
  type DropTarget,
  type TaskMove,
} from '../model/drop-target'
import { BoardColumn } from './board-column'
import { TaskCard, TaskCardContent } from './task-card'

const detectCollisions: CollisionDetection = (args) => {
  const pointerHits = pointerWithin(args)
  if (pointerHits.length === 0) return closestCorners(args)
  const overCard = pointerHits.find(({ id }) => !String(id).startsWith('column:'))
  return overCard === undefined ? pointerHits : [overCard]
}

const MOUSE_ACTIVATION = { activationConstraint: { distance: 6 } }
const TOUCH_HOLD_ACTIVATION = { activationConstraint: { delay: 250, tolerance: 8 } }
const AUTO_SCROLL = { acceleration: 5 }

interface PendingMove {
  taskId: string
  move: TaskMove
}

interface MoveHandlers {
  onError?: () => void
}

interface Props {
  board: ProjectBoard
  tasks: readonly Task[]
  commitCounts: ReadonlyMap<string, number>
  onMove?: (taskId: string, move: TaskMove, handlers?: MoveHandlers) => void
  onOpenTask: (task: Task) => void
  onDeleteTask?: (task: Task) => void
  onAddTask?: (columnId: string) => void
}

const isMoveSynced = (tasks: readonly Task[], pending: PendingMove): boolean => {
  const actual = tasks.find(({ id }) => id === pending.taskId)
  return (
    actual !== undefined &&
    actual.column_id === pending.move.columnId &&
    isSamePosition(actual.position, pending.move.position)
  )
}

export const TaskBoard = ({
  board,
  tasks,
  commitCounts,
  onMove,
  onOpenTask,
  onDeleteTask,
  onAddTask,
}: Props) => {
  const sensors = useSensors(
    useSensor(MouseSensor, MOUSE_ACTIVATION),
    useSensor(TouchSensor, TOUCH_HOLD_ACTIVATION),
  )
  const [activeId, setActiveId] = useState<string | null>(null)
  const [activeWidth, setActiveWidth] = useState<number | null>(null)
  const [activeHeight, setActiveHeight] = useState<number | null>(null)
  const [dropTarget, setDropTarget] = useState<DropTarget | null>(null)
  const [pending, setPending] = useState<PendingMove | null>(null)
  const [committedTasks, setCommittedTasks] = useState<readonly Task[] | null>(null)
  const originRef = useRef<Task | null>(null)
  const dropTargetRef = useRef<DropTarget | null>(null)

  const boardTasks = useMemo(() => {
    if (pending !== null && committedTasks !== null && !isMoveSynced(tasks, pending)) {
      return committedTasks
    }
    return tasks
  }, [committedTasks, pending, tasks])

  const activeTask = activeId === null ? undefined : boardTasks.find(({ id }) => id === activeId)
  const columns = useMemo(() => board.columns.toSorted(byPosition), [board.columns])
  const byColumn = useMemo(
    () => Map.groupBy(boardTasks.toSorted(byPosition), (task) => task.column_id),
    [boardTasks],
  )
  const featuresById = useMemo(
    () => new Map(board.features.map((feature) => [feature.id, feature])),
    [board.features],
  )
  const membersById = useMemo(
    () => new Map(board.members.map((member) => [member.user_id, member])),
    [board.members],
  )

  const startDrag = ({ active }: DragStartEvent) => {
    const origin = boardTasks.find(({ id }) => id === active.id) ?? null
    originRef.current = origin
    dropTargetRef.current = null
    setPending(null)
    setCommittedTasks(null)
    setDropTarget(null)
    setActiveId(String(active.id))
    setActiveWidth(active.rect.current.initial?.width ?? null)
    setActiveHeight(active.rect.current.initial?.height ?? null)
  }

  const overDrag = ({ active, over }: DragOverEvent) => {
    if (over === null) return
    const target = resolveDropTarget(boardTasks, String(active.id), String(over.id))
    if (target === null) return
    dropTargetRef.current = target
    setDropTarget((current) =>
      current?.columnId === target.columnId && current.index === target.index ? current : target,
    )
  }

  const endDrag = ({ over }: DragEndEvent) => {
    const origin = originRef.current
    const target = dropTargetRef.current
    const move =
      origin === null || over === null || target === null
        ? null
        : moveFromTarget(origin, boardTasks, target)

    setActiveId(null)
    setActiveWidth(null)
    setActiveHeight(null)
    setDropTarget(null)
    dropTargetRef.current = null
    originRef.current = null

    if (origin === null || move === null) {
      setPending(null)
      setCommittedTasks(null)
      return
    }

    const nextTasks = applyMove(boardTasks, origin.id, move)
    setCommittedTasks(nextTasks)
    setPending({ taskId: origin.id, move })
    onMove?.(origin.id, move, {
      onError: () => {
        setPending(null)
        setCommittedTasks(null)
      },
    })
  }

  const cancelDrag = () => {
    originRef.current = null
    dropTargetRef.current = null
    setPending(null)
    setCommittedTasks(null)
    setDropTarget(null)
    setActiveId(null)
    setActiveWidth(null)
    setActiveHeight(null)
  }

  const renderTask = (task: Task) => (
    <TaskCard
      task={task}
      features={task.feature_ids.flatMap((id) => featuresById.get(id) ?? [])}
      assignee={task.assignee_id === null ? undefined : membersById.get(task.assignee_id)}
      commitCount={commitCounts.get(task.id) ?? 0}
      isDraggable={onMove !== undefined}
      onOpen={() => onOpenTask(task)}
      onDelete={onDeleteTask && (() => onDeleteTask(task))}
    />
  )

  return (
    <DndContext
      sensors={sensors}
      autoScroll={AUTO_SCROLL}
      collisionDetection={detectCollisions}
      onDragStart={startDrag}
      onDragOver={overDrag}
      onDragCancel={cancelDrag}
      onDragEnd={endDrag}
    >
      <div
        className={cn(
          'scrollbar-none flex min-h-0 w-full flex-1 scroll-px-4 items-stretch gap-[0.9rem] overflow-x-auto overscroll-x-contain px-4 pt-4 pb-7 md:px-6',
          activeId === null && 'snap-x snap-mandatory md:snap-none',
        )}
      >
        {columns.map((column) => (
          <BoardColumn
            key={column.id}
            column={column}
            tasks={byColumn.get(column.id) ?? []}
            activeId={activeId}
            dropIndex={dropTarget?.columnId === column.id ? dropTarget.index : null}
            dropHeight={activeHeight}
            renderTask={renderTask}
            onAddTask={onAddTask && (() => onAddTask(column.id))}
          />
        ))}
      </div>
      <DragOverlay dropAnimation={null}>
        {activeTask && (
          <TaskCardContent
            task={activeTask}
            features={activeTask.feature_ids.flatMap((id) => featuresById.get(id) ?? [])}
            assignee={
              activeTask.assignee_id === null ? undefined : membersById.get(activeTask.assignee_id)
            }
            commitCount={commitCounts.get(activeTask.id) ?? 0}
            className="scale-[1.02] cursor-grabbing border-border-strong shadow-panel transition-transform duration-150 ease-[var(--ease-out)] motion-reduce:transition-none starting:scale-100"
            style={{ width: activeWidth ?? undefined }}
          />
        )}
      </DragOverlay>
    </DndContext>
  )
}
