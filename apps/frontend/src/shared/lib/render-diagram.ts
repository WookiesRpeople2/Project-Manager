export interface Diagram {
  src: string
  width: number
  height: number
}

export const renderDiagram = async (source: string): Promise<Diagram> => {
  const { default: mermaid } = await import('mermaid')
  const { svg, width, height } = await mermaid.render('diagram', source, {
    config: { theme: 'dark' },
  })
  return { src: `data:image/svg+xml,${encodeURIComponent(svg)}`, width, height }
}
