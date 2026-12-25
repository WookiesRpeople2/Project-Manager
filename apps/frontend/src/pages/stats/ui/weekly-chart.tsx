import type { WeekCount } from '../model/project-stats'
import { weeklyImage } from '../model/stats-image'
import { ChartPanel, type ChartExport } from './chart-panel'

const TITLE = 'Tasks done per week'

interface Props extends ChartExport {
  weeks: readonly WeekCount[]
}

export const WeeklyChart = ({ weeks, ...chartExport }: Props) => {
  const highest = Math.max(...weeks.map(({ count }) => count), 1)

  return (
    <ChartPanel
      {...chartExport}
      title={TITLE}
      description="By the week, starting Monday, in which a task last moved to the done column or past it"
      isEmpty={weeks.every(({ count }) => count === 0)}
      drawImage={async () => weeklyImage(TITLE, weeks)}
    >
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
    </ChartPanel>
  )
}
