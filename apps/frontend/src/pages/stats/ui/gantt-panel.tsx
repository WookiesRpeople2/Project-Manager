import type { SprintDetail } from '@/shared/api'
import { downloadBlob } from '@/shared/lib/download-blob'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { Panel } from '@/shared/ui/panel'

import { buildGantt, isDated } from '../model/gantt'
import { ganttImage } from '../model/gantt-image'
import { SprintGantt } from './sprint-gantt'

interface Props {
  projectSlug: string
  sprints: readonly SprintDetail[]
  report: FeedbackReport
}

export const GanttPanel = ({ projectSlug, sprints, report }: Props) => {
  const exportGantt = async () => {
    const gantt = buildGantt(sprints)
    if (gantt === null) return
    report.clear()
    try {
      downloadBlob(await ganttImage(gantt), `${projectSlug}-gantt.png`)
    } catch (error) {
      report.failure(error)
    }
  }

  return (
    <Panel>
      <div className="flex items-center justify-between gap-3">
        <div>
          <h2 className="text-base">Sprint Gantt</h2>
          <p className="text-sm text-muted-foreground">Built from sprint start and end dates</p>
        </div>
        <Button
          variant="outline"
          disabled={!sprints.some(isDated)}
          onClick={() => void exportGantt()}
        >
          Export PNG
        </Button>
      </div>
      <SprintGantt sprints={sprints} />
    </Panel>
  )
}
