import type { SprintDetail } from '@/shared/api'

import { buildGantt } from '../model/gantt'
import { ganttImage } from '../model/gantt-image'
import { ChartPanel, type ChartExport } from './chart-panel'
import { SprintGantt } from './sprint-gantt'

interface Props extends ChartExport {
  sprints: readonly SprintDetail[]
}

export const GanttPanel = ({ sprints, ...chartExport }: Props) => {
  const gantt = buildGantt(sprints)

  return (
    <ChartPanel
      {...chartExport}
      title="Sprint Gantt"
      description="Built from sprint start and end dates"
      isEmpty={gantt === null}
      drawImage={async () => {
        if (gantt === null) throw new Error('No sprint has dates yet')
        return ganttImage(gantt)
      }}
    >
      <SprintGantt sprints={sprints} />
    </ChartPanel>
  )
}
