import { lazy, Suspense } from 'react'

import { Markdown } from '@/shared/ui/markdown'

import type { CrepeEditorProps } from './crepe-editor'

const CrepeEditor = lazy(async () => {
  const { CrepeEditor: component } = await import('./crepe-editor')
  return { default: component }
})

export const MarkdownEditor = (props: CrepeEditorProps) => (
  <Suspense fallback={<Markdown className={props.className}>{props.defaultValue}</Markdown>}>
    <CrepeEditor {...props} />
  </Suspense>
)
