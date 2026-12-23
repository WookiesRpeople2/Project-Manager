import type { SprintStatus } from '@/shared/api'
import { formatRange } from '@/shared/lib/date-range'

import { chartFont, chartImage, cssColor as color, fitText } from './chart-image'
import type { Gantt } from './gantt'

const WIDTH = 1280
const LABEL = 260
const HEADER = 48
const ROW = 60
const BAR = 28
const PADDING = 16
const EDGE = 40

const BARS: Record<SprintStatus, { from: string; to: string; text: string }> = {
  planned: { from: '#3a4550', to: '#4a5560', text: '--foreground' },
  active: { from: '#1f8f66', to: '#3ddc97', text: '--brand-foreground' },
  completed: { from: '#3b4d7a', to: '#5b8def', text: '--foreground' },
}

export const ganttImage = async ({ rows, ticks, today }: Gantt): Promise<Blob> => {
  const height = HEADER + rows.length * ROW
  const chart = WIDTH - LABEL - EDGE * 2
  const at = (percent: number) => LABEL + EDGE + (chart * percent) / 100

  return chartImage(WIDTH, height, (context) => {
    context.fillStyle = color('--secondary')
    context.fillRect(0, 0, WIDTH, HEADER)

    context.fillStyle = color('--muted-foreground')
    context.font = chartFont('12px')
    context.fillText('SPRINT', PADDING, HEADER / 2)
    context.textAlign = 'center'
    for (const { left, label } of ticks) context.fillText(label, at(left), HEADER / 2)
    context.textAlign = 'left'

    for (const [index, { sprint, left, width }] of rows.entries()) {
      const top = HEADER + index * ROW
      const middle = top + ROW / 2
      const bar = BARS[sprint.status]
      const barWidth = (chart * width) / 100

      context.fillStyle = color('--border')
      context.fillRect(0, top, WIDTH, 1)

      context.fillStyle = color('--foreground')
      context.font = chartFont('600 14px')
      context.fillText(fitText(context, sprint.name, LABEL - PADDING * 2), PADDING, middle - 10)
      context.fillStyle = color('--muted-foreground')
      context.font = chartFont('12px')
      context.fillText(
        `${sprint.status} · ${formatRange(sprint.starts_on, sprint.ends_on)}`,
        PADDING,
        middle + 11,
      )

      const gradient = context.createLinearGradient(at(left), 0, at(left) + barWidth, 0)
      gradient.addColorStop(0, bar.from)
      gradient.addColorStop(1, bar.to)
      context.fillStyle = gradient
      context.beginPath()
      context.roundRect(at(left), middle - BAR / 2, barWidth, BAR, BAR / 2)
      context.fill()

      context.fillStyle = color(bar.text)
      context.font = chartFont('600 12px')
      context.fillText(fitText(context, sprint.name, barWidth - 24), at(left) + 12, middle)
    }

    context.fillStyle = color('--border')
    context.fillRect(LABEL, 0, 1, height)

    if (today !== null) {
      context.strokeStyle = color('--brand')
      context.setLineDash([4, 4])
      context.beginPath()
      context.moveTo(at(today), HEADER)
      context.lineTo(at(today), height)
      context.stroke()
      context.fillStyle = color('--brand')
      context.font = chartFont('600 10px')
      context.fillText('TODAY', at(today) + 5, HEADER + 9)
    }
  })
}
