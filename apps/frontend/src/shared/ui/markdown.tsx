import { cn } from 'cn'
import ReactMarkdown, { type Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'

import { withToken } from '@/shared/api'
import { normalizeTaskLists } from '@/shared/lib/task-lists'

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
