import { cn } from 'cn'
import { isValidElement } from 'react'
import ReactMarkdown, { type Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'

import { withToken } from '@/shared/api'
import { normalizeTaskLists } from '@/shared/lib/task-lists'
import { MermaidDiagram } from '@/shared/ui/mermaid-diagram'

interface Props {
  children: string
  className?: string
}

const PLUGINS = [remarkGfm]

const COMPONENTS: Components = {
  img: ({ src, alt }) => (
    <img src={typeof src === 'string' ? withToken(src) : undefined} alt={alt ?? ''} />
  ),
  a: ({ href, children }) => (
    <a href={href === undefined ? undefined : withToken(href)} target="_blank" rel="noreferrer">
      {children}
    </a>
  ),
  pre: ({ children }) => {
    const code = isValidElement<{ className?: string; children?: unknown }>(children)
      ? children.props
      : null
    const block = <pre>{children}</pre>
    return code?.className === 'language-mermaid' ? (
      <MermaidDiagram source={String(code.children)} fallback={block} />
    ) : (
      block
    )
  },
  input: ({ checked }) => (
    <input
      type="checkbox"
      checked={checked ?? false}
      disabled
      readOnly
      aria-label={checked ? 'Completed todo' : 'Open todo'}
    />
  ),
}

export const Markdown = ({ children, className }: Props) => (
  <div className={cn('markdown', className)}>
    <ReactMarkdown remarkPlugins={PLUGINS} components={COMPONENTS}>
      {normalizeTaskLists(children)}
    </ReactMarkdown>
  </div>
)
