import { useSortable } from '@dnd-kit/sortable'
import { cn } from 'cn'
import type { ComponentProps } from 'react'

import { FeatureChip } from '@/entities/task'
import type { Feature, ProjectMember, Task, TaskPriority } from '@/shared/api'
import { initials } from '@/shared/lib/initials'
import { pluralize } from '@/shared/lib/pluralize'
import { Badge } from '@/shared/ui/badge'
import { Button } from '@/shared/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/shared/ui/tooltip'

import { TaskNumber } from './task-number'

const PRIORITY_COLORS: Partial<Record<TaskPriority, string>> = {
  urgent: 'text-warning',
  high: 'text-warning',
  low: 'text-muted-foreground',
}

const MAX_DOTS = 3

const CARD_SURFACE =
  'grid gap-[0.35rem] rounded-md border border-border bg-secondary p-[0.7rem] select-none'

type TaskCardContentProps = ComponentProps<'article'> & {
  task: Task
  features: readonly Feature[]
  assignee: ProjectMember | undefined
  commitCount: number
  onOpen?: () => void
  onDelete?: () => void
}

export const TaskCardContent = ({
  task,
  features,
  assignee,
  commitCount,
  onOpen,
  onDelete,
  className,
  style,
  ...rest
}: TaskCardContentProps) => {
  const { goal, criteria } = task.spec
  const [mainFeature, ...otherFeatures] = features
  const hiddenCount = otherFeatures.length - MAX_DOTS

  return (
    <article className={cn(CARD_SURFACE, className)} style={style} {...rest}>
      <div className="flex items-center justify-between gap-2">
        <TaskNumber task={task} />
        <div className="inline-flex items-center gap-[0.35rem]">
          <span
            className={cn(
              'text-[0.66rem] font-bold tracking-[0.05em] uppercase',
              PRIORITY_COLORS[task.priority],
            )}
          >
            {task.priority}
          </span>
          {onDelete && (
            <Tooltip>
              <TooltipTrigger
                render={
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label="Delete task"
                    className="relative z-1 opacity-0 group-focus-within/card:opacity-100 group-hover/card:opacity-100 hover:bg-destructive/12 hover:text-destructive pointer-coarse:opacity-100 pointer-coarse:after:absolute pointer-coarse:after:-inset-2.5"
                    onMouseDown={(event) => event.stopPropagation()}
                    onTouchStart={(event) => event.stopPropagation()}
                    onClick={(event) => {
                      event.stopPropagation()
                      onDelete()
                    }}
                  />
                }
              >
                ×
              </TooltipTrigger>
              <TooltipContent>Delete task</TooltipContent>
            </Tooltip>
          )}
        </div>
      </div>
      <h3 className="text-[0.95rem] font-[650] tracking-[-0.015em]">
        {onOpen ? (
          <button type="button" className="text-left after:absolute after:inset-0" onClick={onOpen}>
            {task.title}
          </button>
        ) : (
          task.title
        )}
      </h3>
      {goal !== '' && <p className="text-[0.82rem] text-muted-foreground">{goal}</p>}
      {(task.story_points !== null || commitCount > 0 || criteria.length > 0) && (
        <div className="inline-flex flex-wrap gap-[0.3rem]">
          {task.story_points !== null && <Badge>{pluralize(task.story_points, 'point')}</Badge>}
          {commitCount > 0 && <Badge>{pluralize(commitCount, 'commit')}</Badge>}
          {criteria.length > 0 && (
            <Badge>
              {criteria.filter(({ done }) => done).length}/{criteria.length} criteria
            </Badge>
          )}
        </div>
      )}
      <div className="mt-[0.15rem] flex min-h-[1.4rem] items-center justify-between gap-2">
        <Tooltip>
          <TooltipTrigger
            render={
              <div className="inline-flex min-w-0 flex-1 items-center gap-[0.35rem] overflow-hidden" />
            }
          >
            {mainFeature && <FeatureChip feature={mainFeature} />}
            {otherFeatures.length > 0 && (
              <span className="inline-flex shrink-0 items-center gap-[0.2rem]">
                {otherFeatures.slice(0, MAX_DOTS).map(({ id, color }) => (
                  <span
                    key={id}
                    className="size-2 rounded-full inset-ring-1 inset-ring-white/12"
                    style={{ background: color }}
                  />
                ))}
                {hiddenCount > 0 && (
                  <span className="text-[0.65rem] leading-none font-bold text-muted-foreground">
                    +{hiddenCount}
                  </span>
                )}
              </span>
            )}
          </TooltipTrigger>
          {features.length > 0 && (
            <TooltipContent>{features.map(({ name }) => name).join(', ')}</TooltipContent>
          )}
        </Tooltip>
        {assignee && (
          <Tooltip>
            <TooltipTrigger
              render={
                <span className="inline-grid size-[22px] shrink-0 place-items-center rounded-md border border-brand/30 bg-brand-soft text-[0.6rem] font-bold text-brand" />
              }
            >
              {initials(assignee.name)}
            </TooltipTrigger>
            <TooltipContent>{assignee.name}</TooltipContent>
          </Tooltip>
        )}
      </div>
    </article>
  )
}

interface Props {
  task: Task
  features: readonly Feature[]
  assignee: ProjectMember | undefined
  commitCount: number
  isDraggable: boolean
  onOpen: () => void
  onDelete?: () => void
}

export const TaskCard = ({
  task,
  features,
  assignee,
  commitCount,
  isDraggable,
  onOpen,
  onDelete,
}: Props) => {
  const { attributes, listeners, setNodeRef, isDragging } = useSortable({
    id: task.id,
    disabled: !isDraggable,
    animateLayoutChanges: () => false,
  })

  return (
    <TaskCardContent
      ref={setNodeRef}
      task={task}
      features={features}
      assignee={assignee}
      commitCount={commitCount}
      onOpen={onOpen}
      onDelete={onDelete}
      className={cn(
        'group/card relative touch-manipulation transition-transform duration-150 ease-[var(--ease-out)] [-webkit-touch-callout:none] hover:border-border-strong active:scale-[0.98] motion-reduce:active:scale-100',
        isDraggable && 'cursor-grab',
        isDragging && 'pointer-events-none opacity-0',
      )}
      {...(isDraggable ? attributes : {})}
      {...(isDraggable ? listeners : {})}
    />
  )
}
