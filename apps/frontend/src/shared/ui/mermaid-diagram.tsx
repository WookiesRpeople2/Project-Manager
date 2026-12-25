import { useQuery } from '@tanstack/react-query'
import type { ReactNode } from 'react'

import { renderDiagram } from '@/shared/lib/render-diagram'

interface Props {
  source: string
  fallback: ReactNode
}

export const MermaidDiagram = ({ source, fallback }: Props) => {
  const { data: diagram } = useQuery({
    queryKey: ['diagram', source],
    queryFn: () => renderDiagram(source),
    staleTime: Infinity,
    retry: false,
  })
  if (diagram === undefined) return fallback
  return <img {...diagram} alt={`Diagram: ${source}`} className="mermaid-diagram" />
}
