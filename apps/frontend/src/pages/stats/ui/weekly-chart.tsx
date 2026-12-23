import { Panel } from '@/shared/ui/panel'

import type { WeekCount } from '../model/project-stats'

interface Props {
  weeks: readonly WeekCount[]
}

export const WeeklyChart = ({ weeks }: Props) => {
  const highest = Math.max(...weeks.map(({ count }) => count), 1)

  return (
    <Panel>
      <div>
        <h2 className="text-base">Tasks done per week</h2>
        <p className="text-sm text-muted-foreground">
          By the week, starting Monday, in which a task last reached the final column
        </p>
      </div>
      <ol className="grid h-48 auto-cols-fr grid-flow-col gap-2">
        {weeks.map(({ key, label, count }) => (
          <li key={key} className="grid grid-rows-[1fr_auto] gap-2 text-center text-xs">
            <div className="flex flex-col justify-end gap-1 border-b border-border">
              <span className="font-semibold tabular-nums">{count}</span>
              <div
                aria-hidden="true"
                className="mx-auto w-full max-w-10 rounded-t bg-brand"
                style={{ height: `${(count / highest) * 80}%` }}
              />
            </div>
            <span className="text-muted-foreground max-[800px]:min-h-8">{label}</span>
          </li>
        ))}
      </ol>
    </Panel>
  )
}
