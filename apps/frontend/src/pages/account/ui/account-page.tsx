import { useFeedback } from '@/shared/lib/use-feedback'
import { FeedbackMessage } from '@/shared/ui/feedback-message'

import { ConnectedApps } from './connected-apps'

export const AccountPage = () => {
  const { feedback, report } = useFeedback()

  return (
    <main className="mx-auto w-full max-w-3xl px-4 py-4 sm:px-6">
      <h1 className="mb-3 text-xl font-semibold">Account</h1>
      {feedback && <FeedbackMessage className="mb-3" feedback={feedback} />}
      <ConnectedApps report={report} />
    </main>
  )
}
