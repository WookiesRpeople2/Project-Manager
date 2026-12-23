import type { ReactNode } from 'react'

import { downloadBlob } from '@/shared/lib/download-blob'
import type { FeedbackReport } from '@/shared/lib/use-feedback'
import { Button } from '@/shared/ui/button'
import { Panel } from '@/shared/ui/panel'

export interface ChartExport {
  projectSlug: string
  report: FeedbackReport
}

interface Props extends ChartExport {
  title: string
  description: string
  isEmpty: boolean
  drawImage: () => Promise<Blob>
  children: ReactNode
}

export const ChartPanel = ({
  title,
  description,
  isEmpty,
  drawImage,
  projectSlug,
  report,
  children,
}: Props) => {
  const exportImage = async () => {
    report.clear()
    try {
      const name = title.toLowerCase().replaceAll(' ', '-')
      downloadBlob(await drawImage(), `${projectSlug}-${name}.png`)
    } catch (error) {
      report.failure(error)
    }
  }

  return (
    <Panel className="content-start">
      <div className="flex items-start justify-between gap-3">
        <div>
          <h2 className="text-base">{title}</h2>
          <p className="text-sm text-muted-foreground">{description}</p>
        </div>
        <Button
          variant="outline"
          className="shrink-0"
          aria-label={`Export PNG: ${title}`}
          disabled={isEmpty}
          onClick={() => void exportImage()}
        >
          Export PNG
        </Button>
      </div>
      {children}
    </Panel>
  )
}
