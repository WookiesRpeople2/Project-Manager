import type { ReactNode } from 'react'

import type { SprintObjective } from '@/shared/api'
import { Checkbox } from '@/shared/ui/checkbox'

interface Props {
  objectives: readonly SprintObjective[]
  emptyText: string
  onToggle?: (objective: SprintObjective) => void
  renderAction?: (objective: SprintObjective) => ReactNode
}

const ROW =
  'flex items-center gap-3 rounded-md border border-border bg-background px-[0.65rem] py-[0.55rem]'

export const ObjectiveList = ({ objectives, emptyText, onToggle, renderAction }: Props) => (
  <ul className="grid gap-[0.45rem]">
    {objectives.length === 0 && (
      <li className={`${ROW} border-dashed text-muted-foreground`}>{emptyText}</li>
    )}
    {objectives.map((objective) => (
      <li key={objective.id} className={`${ROW} justify-between`}>
        <label
          htmlFor={`objective-${objective.id}`}
          className="inline-flex min-w-0 flex-1 cursor-pointer items-center gap-[0.55rem] text-[0.88rem] font-semibold text-muted-foreground has-data-checked:line-through"
        >
          <Checkbox
            id={`objective-${objective.id}`}
            checked={objective.done}
            disabled={onToggle === undefined}
            onCheckedChange={() => onToggle?.(objective)}
          />
          <span className="truncate">{objective.title}</span>
        </label>
        {renderAction?.(objective)}
      </li>
    ))}
  </ul>
)
