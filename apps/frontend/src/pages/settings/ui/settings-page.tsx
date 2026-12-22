import { getRouteApi } from '@tanstack/react-router'
import { useEffect, useState } from 'react'

import { useCanEdit } from '@/shared/api'
import { useFeedback } from '@/shared/lib/use-feedback'
import { FeedbackMessage } from '@/shared/ui/feedback-message'

import { oauthFeedback } from '../model/oauth-feedback'
import { GithubAccount } from './github-account'
import { IntegrationsLink } from './integrations-link'
import { Members } from './members'
import { Repositories } from './repositories'
import { SprintAutomation } from './sprint-automation'
import { WorkflowColumns } from './workflow-columns'

const route = getRouteApi('/_authed/projects/$projectId/settings')

export const SettingsPage = () => {
  const { projectId } = route.useParams()
  const canEdit = useCanEdit(projectId)
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const [initialFeedback] = useState(() => oauthFeedback(search))
  const { feedback, report } = useFeedback(initialFeedback)

  useEffect(() => {
    if (search.github !== undefined) void navigate({ search: {}, replace: true })
  }, [navigate, search.github])

  return (
    <main className="mx-auto w-full max-w-7xl px-4 py-4 sm:px-6">
      <h1 className="mb-3 text-xl font-semibold">Project settings</h1>
      {feedback && <FeedbackMessage className="mb-3" feedback={feedback} />}
      <div className="grid items-start gap-3 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <fieldset disabled={!canEdit} className="grid min-w-0 gap-3">
          <WorkflowColumns projectId={projectId} report={report} />
          <Repositories projectId={projectId} report={report} />
        </fieldset>
        <div className="grid min-w-0 gap-3">
          <SprintAutomation key={projectId} projectId={projectId} report={report} />
          <IntegrationsLink projectId={projectId} />
          <GithubAccount report={report} />
          <Members projectId={projectId} report={report} />
        </div>
      </div>
    </main>
  )
}
