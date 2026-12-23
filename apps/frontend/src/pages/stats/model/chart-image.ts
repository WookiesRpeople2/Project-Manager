const SCALE = 2

export const cssColor = (token: string): string =>
  getComputedStyle(document.documentElement).getPropertyValue(token)

export const chartFont = (style: string): string =>
  `${style} ${getComputedStyle(document.documentElement).fontFamily}`

export const fitText = (context: CanvasRenderingContext2D, text: string, width: number): string => {
  if (context.measureText(text).width <= width) return text
  const characters = Array.from(text)
  while (characters.length > 0 && context.measureText(`${characters.join('')}…`).width > width) {
    characters.pop()
  }
  return characters.length === 0 ? '' : `${characters.join('')}…`
}

export const chartImage = async (
  width: number,
  height: number,
  draw: (context: CanvasRenderingContext2D) => void,
): Promise<Blob> => {
  const canvas = document.createElement('canvas')
  canvas.width = width * SCALE
  canvas.height = height * SCALE
  const context = canvas.getContext('2d')
  if (context === null) throw new Error('This browser cannot draw the chart image')

  context.scale(SCALE, SCALE)
  context.textBaseline = 'middle'
  context.fillStyle = cssColor('--background')
  context.fillRect(0, 0, width, height)
  draw(context)

  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (blob === null) reject(new Error('The chart image could not be created'))
      else resolve(blob)
    }, 'image/png')
  })
}
