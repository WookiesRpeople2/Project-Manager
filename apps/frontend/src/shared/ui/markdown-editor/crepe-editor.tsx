import '@milkdown/crepe/theme/common/prosemirror.css'
import '@milkdown/crepe/theme/common/reset.css'
import '@milkdown/crepe/theme/common/block-edit.css'
import '@milkdown/crepe/theme/common/cursor.css'
import '@milkdown/crepe/theme/common/image-block.css'
import '@milkdown/crepe/theme/common/link-tooltip.css'
import '@milkdown/crepe/theme/common/list-item.css'
import '@milkdown/crepe/theme/common/placeholder.css'
import '@milkdown/crepe/theme/common/table.css'
import '@milkdown/crepe/theme/common/toolbar.css'
import './markdown-editor.css'
import { CrepeBuilder } from '@milkdown/crepe/builder'
import { blockEdit } from '@milkdown/crepe/feature/block-edit'
import { cursor } from '@milkdown/crepe/feature/cursor'
import { imageBlock } from '@milkdown/crepe/feature/image-block'
import { linkTooltip } from '@milkdown/crepe/feature/link-tooltip'
import { listItem } from '@milkdown/crepe/feature/list-item'
import { placeholder as placeholderFeature } from '@milkdown/crepe/feature/placeholder'
import { table } from '@milkdown/crepe/feature/table'
import { toolbar } from '@milkdown/crepe/feature/toolbar'
import { editorViewCtx } from '@milkdown/kit/core'
import { Selection } from '@milkdown/kit/prose/state'
import { insert } from '@milkdown/kit/utils'
import { cn } from 'cn'
import {
  useEffectEvent,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type ClipboardEvent,
  type DragEvent,
  type MouseEvent,
  type Ref,
} from 'react'

import { withToken } from '@/shared/api'
import { normalizeTaskLists } from '@/shared/lib/task-lists'

import { mermaidBlocks } from './mermaid-block'

export interface MarkdownEditorHandle {
  focus: () => void
  insert: (markdown: string) => void
  replace: (markdown: string) => void
}

export interface CrepeEditorProps {
  ref?: Ref<MarkdownEditorHandle>
  defaultValue: string
  onChange: (markdown: string) => void
  label: string
  placeholder: string
  className?: string
  hasBlockMenu?: boolean
  onFile?: (file: File) => void
  onImage?: (file: File) => Promise<string>
}

const openFile = (event: MouseEvent) => {
  const link = event.target instanceof Element ? event.target.closest('a.link-display') : null
  const href = link?.getAttribute('href') ?? ''
  if (withToken(href) === href) return
  event.preventDefault()
  window.open(withToken(href), '_blank', 'noreferrer')
}

export const CrepeEditor = ({
  ref,
  defaultValue,
  onChange,
  label,
  placeholder,
  className,
  hasBlockMenu = false,
  onFile,
  onImage,
}: CrepeEditorProps) => {
  const root = useRef<HTMLDivElement>(null)
  const [initial] = useState({
    markdown: normalizeTaskLists(defaultValue),
    label,
    placeholder,
    hasBlockMenu,
  })
  const emit = useEffectEvent(onChange)
  const uploadImage = useEffectEvent(async (file: File) => (await onImage?.(file)) ?? '')
  const crepe = useRef<{ editor: CrepeBuilder; wasFocused: boolean } | null>(null)

  useLayoutEffect(() => {
    if (root.current === null) return undefined
    let flush = () => {}
    const editor = new CrepeBuilder({
      root: root.current,
      defaultValue: initial.markdown,
      preserveSource: true,
      ariaLabel: initial.label,
      tabIndent: initial.hasBlockMenu,
    })
      .addFeature(cursor)
      .addFeature(imageBlock, {
        proxyDomURL: withToken,
        onUpload: (file) => uploadImage(file),
      })
      .addFeature(linkTooltip)
      .addFeature(listItem)
      .addFeature(placeholderFeature, {
        text: initial.placeholder,
        mode: initial.hasBlockMenu ? 'block' : 'doc',
      })
      .addFeature(table)
      .addFeature(toolbar)
      .on((listener) => {
        listener.markdownUpdated((_ctx, markdown) => emit(markdown))
        flush = () => listener.flush()
        listener.blur(flush)
        listener.focus(() => {
          if (crepe.current !== null) crepe.current.wasFocused = true
        })
      })
    if (initial.hasBlockMenu) editor.addFeature(blockEdit)
    editor.editor.use(mermaidBlocks)
    let isClosed = false
    const create = async () => {
      await editor.create()
      if (!isClosed) crepe.current = { editor, wasFocused: false }
    }
    const created = create()
    return () => {
      flush()
      isClosed = true
      crepe.current = null
      void created.then(() => editor.destroy())
    }
  }, [initial])

  useImperativeHandle(ref, () => ({
    focus: () =>
      crepe.current?.editor.editor.action((ctx) => {
        ctx.get(editorViewCtx).focus()
      }),
    insert: (markdown) => {
      const { editor, wasFocused } = crepe.current ?? {}
      editor?.editor.action((ctx) => {
        const view = ctx.get(editorViewCtx)
        const { doc, selection, tr } = view.state
        const target = wasFocused ? Selection.near(selection.$to) : Selection.atEnd(doc)
        view.dispatch(tr.setSelection(target))
        insert(markdown, !markdown.startsWith('!'))(ctx)
        view.focus()
      })
    },
    replace: (markdown) => crepe.current?.editor.setMarkdown(markdown),
  }))

  const takeFile = (event: ClipboardEvent | DragEvent, data: DataTransfer, textType: string) => {
    const [file] = data.files
    if (onFile === undefined || file === undefined || data.types.includes(textType)) return
    event.preventDefault()
    event.stopPropagation()
    onFile(file)
  }

  return (
    <div
      ref={root}
      role="presentation"
      className={cn('markdown-editor', hasBlockMenu && 'markdown-page', className)}
      onClickCapture={openFile}
      onPasteCapture={(event) => takeFile(event, event.clipboardData, 'text/plain')}
      onDropCapture={(event) => takeFile(event, event.dataTransfer, 'text/html')}
    />
  )
}
