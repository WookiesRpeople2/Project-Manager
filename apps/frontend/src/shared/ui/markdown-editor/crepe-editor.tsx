import '@milkdown/crepe/theme/common/prosemirror.css'
import '@milkdown/crepe/theme/common/reset.css'
import '@milkdown/crepe/theme/common/cursor.css'
import '@milkdown/crepe/theme/common/image-block.css'
import '@milkdown/crepe/theme/common/link-tooltip.css'
import '@milkdown/crepe/theme/common/list-item.css'
import '@milkdown/crepe/theme/common/placeholder.css'
import '@milkdown/crepe/theme/common/table.css'
import '@milkdown/crepe/theme/common/toolbar.css'
import './markdown-editor.css'
import { CrepeBuilder } from '@milkdown/crepe/builder'
import { cursor } from '@milkdown/crepe/feature/cursor'
import { imageBlock } from '@milkdown/crepe/feature/image-block'
import { linkTooltip } from '@milkdown/crepe/feature/link-tooltip'
import { listItem } from '@milkdown/crepe/feature/list-item'
import { placeholder as placeholderFeature } from '@milkdown/crepe/feature/placeholder'
import { table } from '@milkdown/crepe/feature/table'
import { toolbar } from '@milkdown/crepe/feature/toolbar'
import { cn } from 'cn'
import { useEffectEvent, useLayoutEffect, useRef, useState, type MouseEvent } from 'react'

import { withToken } from '@/shared/api'
import { normalizeTaskLists } from '@/shared/lib/task-lists'

export interface CrepeEditorProps {
  defaultValue: string
  onChange: (markdown: string) => void
  label: string
  placeholder: string
  className?: string
}

const openFile = (event: MouseEvent) => {
  const link = event.target instanceof Element ? event.target.closest('a.link-display') : null
  const href = link?.getAttribute('href') ?? ''
  if (withToken(href) === href) return
  event.preventDefault()
  window.open(withToken(href), '_blank', 'noreferrer')
}

export const CrepeEditor = ({
  defaultValue,
  onChange,
  label,
  placeholder,
  className,
}: CrepeEditorProps) => {
  const root = useRef<HTMLDivElement>(null)
  const [initial] = useState({ markdown: normalizeTaskLists(defaultValue), label, placeholder })
  const emit = useEffectEvent(onChange)

  useLayoutEffect(() => {
    if (root.current === null) return undefined
    let flush = () => {}
    const editor = new CrepeBuilder({
      root: root.current,
      defaultValue: initial.markdown,
      preserveSource: true,
      ariaLabel: initial.label,
      tabIndent: false,
    })
      .addFeature(cursor)
      .addFeature(imageBlock, { proxyDomURL: withToken })
      .addFeature(linkTooltip)
      .addFeature(listItem)
      .addFeature(placeholderFeature, { text: initial.placeholder, mode: 'doc' })
      .addFeature(table)
      .addFeature(toolbar)
      .on((listener) => {
        listener.markdownUpdated((_ctx, markdown) => emit(markdown))
        flush = () => listener.flush()
        listener.blur(flush)
      })
    const created = editor.create()
    return () => {
      flush()
      void created.then(() => editor.destroy())
    }
  }, [initial])

  return (
    <div
      ref={root}
      role="presentation"
      className={cn('markdown-editor', className)}
      onClickCapture={openFile}
    />
  )
}
