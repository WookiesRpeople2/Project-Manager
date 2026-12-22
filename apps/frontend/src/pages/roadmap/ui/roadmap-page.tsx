import { useSuspenseQuery } from '@tanstack/react-query'
import { getRouteApi } from '@tanstack/react-router'
import { useState } from 'react'

import { projectQueries, sprintQueries, useCanEdit } from '@/shared/api'
import { downloadBlob } from '@/shared/lib/download-blob'
import { pluralize } from '@/shared/lib/pluralize'
import { useFeedback } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { FeedbackMessage } from '@/shared/ui/feedback-message'
import { Panel } from '@/shared/ui/panel'

import { buildGantt, isDated } from '../model/gantt'
import { ganttImage } from '../model/gantt-image'
import { CreateMilestoneForm } from './create-milestone-form'
import { MilestoneBoard } from './milestone-board'
import { SprintGantt } from './sprint-gantt'

const route = getRouteApi('/_authed/projects/$projectId/roadmap')

export const RoadmapPage = () => {
  const { projectId } = route.useParams()
  const { data: board } = useSuspenseQuery(projectQueries.board(projectId))
  const { data: items } = useSuspenseQuery(projectQueries.roadmap(projectId))
  const { data: sprints } = useSuspenseQuery(sprintQueries.list(projectId))
  const { feedback, report } = useFeedback()
  const canEdit = useCanEdit(projectId)
  const [isCreating, setIsCreating] = useState(false)
  const [animateCreateForm, setAnimateCreateForm] = useState(false)
  const [isGanttShown, setIsGanttShown] = useState(false)

  const generateGantt = () => {
    const count = sprints.filter(isDated).length
    setIsGanttShown(true)
    report.success(
      count > 0 ? `Gantt built from ${pluralize(count, 'sprint')}` : 'No dated sprints found',
    )
  }

  const exportGantt = async () => {
    const gantt = buildGantt(sprints)
    if (gantt === null) return
    report.clear()
    try {
      downloadBlob(await ganttImage(gantt), `${board.project.slug}-gantt.png`)
    } catch (error) {
      report.failure(error)
    }
  }

  return (
    <div className="flex flex-1 flex-col">
      <main className="mx-auto grid w-[min(1120px,100%)] gap-5 px-[1.35rem] pt-[1.6rem] pb-12">
        <section className="relative flex items-end justify-between gap-6 overflow-hidden rounded-2xl border border-border bg-[linear-gradient(135deg,rgba(61,220,151,0.08),transparent_42%),linear-gradient(180deg,var(--card),var(--secondary))] px-6 py-[1.4rem] after:pointer-events-none after:absolute after:right-[-10%] after:bottom-[-40%] after:size-[280px] after:bg-[radial-gradient(circle,rgba(61,220,151,0.16),transparent_68%)] max-[800px]:flex-col max-[800px]:items-stretch">
          <div>
            <p className="mb-[0.35rem] text-[0.72rem] font-bold tracking-[0.08em] text-brand uppercase">
              {board.project.name}
            </p>
            <h1 className="mb-[0.45rem] text-[clamp(1.45rem,2.4vw,1.9rem)] tracking-[-0.03em]">
              Product roadmap
            </h1>
            <p className="max-w-[42rem] text-muted-foreground">
              Plan milestones, themes, and delivery windows. Drag cards between columns, or generate
              a Gantt chart from sprint dates.
            </p>
          </div>
          <div className="relative z-1 flex flex-wrap gap-[0.6rem] max-[800px]:*:flex-1">
            <Button onClick={generateGantt}>Generate Gantt</Button>
            {canEdit && (
              <Button
                variant="outline"
                className="border-white aria-expanded:border-white"
                aria-expanded={isCreating}
                onClick={(event) => {
                  setAnimateCreateForm(event.detail > 0)
                  setIsCreating((isOpen) => !isOpen)
                }}
              >
                {isCreating ? 'Cancel' : '+ Milestone'}
              </Button>
            )}
          </div>
        </section>

        <FeedbackMessage feedback={feedback} className="my-4" />

        {isCreating && (
          <div
            className={
              animateCreateForm
                ? 'transition-[opacity,transform] duration-150 ease-[var(--ease-out)] motion-reduce:transition-opacity motion-reduce:duration-100 starting:-translate-y-1 starting:opacity-0 motion-reduce:starting:translate-y-0'
                : undefined
            }
          >
            <CreateMilestoneForm
              projectId={projectId}
              sprints={sprints}
              milestoneCount={items.length}
              report={report}
              onClose={() => setIsCreating(false)}
            />
          </div>
        )}
        {isGanttShown && (
          <Panel>
            <div className="flex items-center justify-between gap-3">
              <div>
                <h2 className="mb-[0.2rem]">Sprint Gantt</h2>
                <p className="text-muted-foreground">Built from sprint start and end dates</p>
              </div>
              <div className="flex gap-2">
                <Button
                  variant="outline"
                  disabled={!sprints.some(isDated)}
                  onClick={() => void exportGantt()}
                >
                  Export PNG
                </Button>
                <Button variant="outline" onClick={() => setIsGanttShown(false)}>
                  Hide
                </Button>
              </div>
            </div>
            <SprintGantt sprints={sprints} />
          </Panel>
        )}
        <MilestoneBoard projectId={projectId} items={items} sprints={sprints} report={report} />
      </main>
    </div>
  )
}
