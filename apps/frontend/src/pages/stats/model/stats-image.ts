import { chartFont, chartImage, cssColor, fitText } from './chart-image'
import { percent, progressText, type Progress, type WeekCount } from './project-stats'

const WIDTH = 800
const PADDING = 32
const HEADER = 80
const ROW = 48
const TRACK = 10
const PLOT = 260
const BAR = 48

const drawTitle = (context: CanvasRenderingContext2D, title: string) => {
  context.fillStyle = cssColor('--foreground')
  context.font = chartFont('600 20px')
  context.fillText(title, PADDING, HEADER / 2)
}

export const progressImage = async (
  title: string,
  items: readonly Progress[],
  showTotal: boolean,
): Promise<Blob> =>
  chartImage(WIDTH, HEADER + items.length * ROW + PADDING / 2, (context) => {
    const track = WIDTH - PADDING * 2
    drawTitle(context, title)
    context.font = chartFont('14px')

    for (const [index, item] of items.entries()) {
      const top = HEADER + index * ROW
      const text = progressText(item, showTotal)
      const textWidth = context.measureText(text).width

      context.fillStyle = cssColor('--foreground')
      context.fillText(fitText(context, item.label, track - textWidth - 16), PADDING, top + 8)
      context.fillStyle = cssColor('--muted-foreground')
      context.fillText(text, WIDTH - PADDING - textWidth, top + 8)

      context.fillStyle = cssColor('--border')
      context.fillRect(PADDING, top + 22, track, TRACK)
      context.fillStyle = cssColor('--brand')
      context.fillRect(PADDING, top + 22, (track * percent(item)) / 100, TRACK)
    }
  })

export const weeklyImage = async (title: string, weeks: readonly WeekCount[]): Promise<Blob> =>
  chartImage(WIDTH, HEADER + PLOT + 56, (context) => {
    const highest = Math.max(...weeks.map(({ count }) => count), 1)
    const slot = (WIDTH - PADDING * 2) / weeks.length
    const floor = HEADER + PLOT
    drawTitle(context, title)
    context.textAlign = 'center'

    for (const [index, { count, label }] of weeks.entries()) {
      const center = PADDING + slot * (index + 0.5)
      const height = (count / highest) * (PLOT - 28)

      context.fillStyle = cssColor('--brand')
      context.beginPath()
      context.roundRect(center - BAR / 2, floor - height, BAR, height, [
        Math.min(4, height),
        Math.min(4, height),
        0,
        0,
      ])
      context.fill()
      context.fillStyle = cssColor('--foreground')
      context.font = chartFont('600 14px')
      context.fillText(String(count), center, floor - height - 14)
      context.fillStyle = cssColor('--muted-foreground')
      context.font = chartFont('13px')
      context.fillText(label, center, floor + 24)
    }

    context.fillStyle = cssColor('--border')
    context.fillRect(PADDING, floor, WIDTH - PADDING * 2, 1)
  })
