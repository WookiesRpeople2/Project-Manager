import { Panel } from '@/shared/ui/panel'

import { percent, type Progress } from '../model/project-stats'

interface Props {
  title: string
  description: string
  emptyText: string
  items: readonly Progress[]
  showTotal?: boolean
}

export const ProgressList = ({
  title,
  description,
  emptyText,
  items,
  showTotal = false,
}: Props) => (
  <Panel className="content-start">
    <div>
      <h2 className="text-base">{title}</h2>
      <p className="text-sm text-muted-foreground">{description}</p>
    </div>
    {items.length === 0 ? (
      <p className="text-muted-foreground">{emptyText}</p>
    ) : (
      <ul className="grid gap-3">
        {items.map((item) => (
          <li key={item.id} className="grid gap-1 text-sm">
            <div className="flex justify-between gap-3">
              <span className="min-w-0 truncate">{item.label}</span>
              <span className="shrink-0 text-muted-foreground tabular-nums">
                {showTotal ? `${item.value} of ${item.total}` : item.value}
              </span>
            </div>
            <div aria-hidden="true" className="h-2 overflow-hidden rounded-sm bg-white/6">
              <div className="h-full rounded-sm bg-brand" style={{ width: `${percent(item)}%` }} />
            </div>
          </li>
        ))}
      </ul>
    )}
  </Panel>
)
