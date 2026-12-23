import { cn } from 'cn'
import { useMemo } from 'react'

import type { SprintDetail, SprintStatus } from '@/shared/api'
import { formatRange } from '@/shared/lib/date-range'
import { Badge } from '@/shared/ui/badge'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/shared/ui/tooltip'

import { buildGantt } from '../model/gantt'

const BARS: Record<SprintStatus, string> = {
  planned: 'bg-[linear-gradient(90deg,#3a4550,#4a5560)]',
  active: 'bg-[linear-gradient(90deg,#1f8f66,#3ddc97)] text-brand-foreground',
  completed: 'bg-[linear-gradient(90deg,#3b4d7a,#5b8def)]',
}

const ROW = 'grid min-w-[640px] grid-cols-[11.5rem_1fr] max-[800px]:grid-cols-[8.5rem_1fr]'
const LABEL = 'border-r border-border px-[0.85rem] py-[0.7rem]'

interface Props {
  sprints: readonly SprintDetail[]
}

export const SprintGantt = ({ sprints }: Props) => {
  const gantt = useMemo(() => buildGantt(sprints), [sprints])

  if (gantt === null) {
    return (
      <p className="p-5 text-muted-foreground">
        No sprint dates to chart yet. Set start and end dates on your sprints to see them here.
      </p>
    )
  }

  return (
    <div className="overflow-auto rounded-xl border border-border bg-background [--label:11.5rem] max-[800px]:[--label:8.5rem]">
      <div className={cn(ROW, 'sticky top-0 z-2 border-b border-border bg-secondary')}>
        <div
          className={cn(
            LABEL,
            'text-[0.78rem] font-bold tracking-[0.06em] text-muted-foreground uppercase',
          )}
        >
          Sprint
        </div>
        <div className="relative min-h-[3.1rem]">
          {gantt.ticks.map(({ key, left, label }) => (
            <span
              key={key}
              className="absolute top-[0.55rem] -translate-x-1/2 font-mono text-[0.72rem] whitespace-nowrap text-muted-foreground"
              style={{ left: `${left}%` }}
            >
              {label}
            </span>
          ))}
        </div>
      </div>

      <div className="relative min-w-[640px]">
        {gantt.today !== null && (
          <div
            className="pointer-events-none absolute inset-y-0 z-1 w-0 border-l border-dashed border-[color-mix(in_oklab,var(--brand)_75%,white)]"
            style={{ left: `calc(var(--label) + (100% - var(--label)) * ${gantt.today / 100})` }}
          >
            <span className="absolute top-[0.2rem] left-[0.35rem] text-[0.68rem] font-bold tracking-[0.04em] text-brand uppercase">
              Today
            </span>
          </div>
        )}
        {gantt.rows.map(({ sprint, left, width }) => (
          <div key={sprint.id} className={cn(ROW, 'border-b border-border last:border-b-0')}>
            <div className={cn(LABEL, 'flex flex-col justify-center gap-[0.3rem]')}>
              <strong className="text-[0.88rem] font-[650] tracking-[-0.01em]">
                {sprint.name}
              </strong>
              <Badge variant={sprint.status} className="w-full">
                {sprint.status}
              </Badge>
            </div>
            <div className="relative min-h-[3.1rem] bg-[repeating-linear-gradient(to_right,transparent,transparent_calc(12.5%_-_1px),color-mix(in_oklab,var(--border)_70%,transparent)_12.5%)]">
              <Tooltip>
                <TooltipTrigger
                  render={
                    <div
                      className={cn(
                        'absolute top-[0.7rem] flex h-[1.7rem] items-center overflow-hidden rounded-full px-[0.7rem] inset-ring-1 inset-ring-white/8',
                        BARS[sprint.status],
                      )}
                      style={{ left: `${left}%`, width: `${width}%` }}
                    />
                  }
                >
                  <span className="truncate text-xs font-bold">{sprint.name}</span>
                </TooltipTrigger>
                <TooltipContent>
                  {sprint.name}: {formatRange(sprint.starts_on, sprint.ends_on)}
                </TooltipContent>
              </Tooltip>
            </div>
          </div>
        ))}
      </div>
    </div>
  )
}
