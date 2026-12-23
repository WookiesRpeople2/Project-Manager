import { percent, progressText, type Progress } from '../model/project-stats'
import { progressImage } from '../model/stats-image'
import { ChartPanel, type ChartExport } from './chart-panel'

interface Props extends ChartExport {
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
  ...chartExport
}: Props) => (
  <ChartPanel
    {...chartExport}
    title={title}
    description={description}
    isEmpty={items.length === 0}
    drawImage={async () => progressImage(title, items, showTotal)}
  >
    {items.length === 0 ? (
      <p className="text-muted-foreground">{emptyText}</p>
    ) : (
      <ul className="grid gap-3">
        {items.map((item) => (
          <li key={item.id} className="grid gap-1 text-sm">
            <div className="flex justify-between gap-3">
              <span className="min-w-0 truncate">{item.label}</span>
              <span className="shrink-0 text-muted-foreground tabular-nums">
                {progressText(item, showTotal)}
              </span>
            </div>
            <div aria-hidden="true" className="h-2 overflow-hidden rounded-sm bg-white/6">
              <div className="h-full rounded-sm bg-brand" style={{ width: `${percent(item)}%` }} />
            </div>
          </li>
        ))}
      </ul>
    )}
  </ChartPanel>
)
