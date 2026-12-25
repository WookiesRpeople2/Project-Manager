import { codeBlockSchema } from '@milkdown/kit/preset/commonmark'
import type { Node } from '@milkdown/kit/prose/model'
import { Plugin, TextSelection } from '@milkdown/kit/prose/state'
import { Decoration, DecorationSet, type EditorView, type NodeView } from '@milkdown/kit/prose/view'
import { $prose, $view } from '@milkdown/kit/utils'

import { renderDiagram } from '@/shared/lib/render-diagram'

const codeBlock = (language: string) => {
  const dom = document.createElement('pre')
  const contentDOM = document.createElement('code')
  if (language !== '') dom.dataset.language = language
  dom.append(contentDOM)
  return { dom, contentDOM }
}

const mermaidBlock = (
  initial: Node,
  view: EditorView,
  getPos: () => number | undefined,
): NodeView => {
  const { dom: pre, contentDOM } = codeBlock('mermaid')
  const dom = document.createElement('div')
  dom.className = 'mermaid-block'
  const preview = document.createElement('div')
  preview.contentEditable = 'false'
  const image = document.createElement('img')
  image.className = 'mermaid-diagram'
  image.title = 'Click to edit'
  image.hidden = true
  const mistake = document.createElement('p')
  preview.append(image, mistake)
  dom.append(pre, preview)

  let latest: string | null = null
  const draw = async (source: string) => {
    if (source === latest) return
    latest = source
    try {
      const diagram = source.trim() === '' ? null : await renderDiagram(source)
      if (latest !== source) return
      Object.assign(image, diagram, { alt: `Diagram: ${source}`, hidden: diagram === null })
      mistake.textContent = ''
      dom.toggleAttribute('data-drawn', diagram !== null)
    } catch (error) {
      if (latest !== source) return
      mistake.textContent = error instanceof Error ? error.message : String(error)
      dom.removeAttribute('data-drawn')
    }
  }
  void draw(initial.textContent)

  image.addEventListener('mousedown', (event) => {
    const position = getPos()
    if (position === undefined) return
    event.preventDefault()
    view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, position + 1)))
    view.focus()
  })

  return {
    dom,
    contentDOM,
    update: (node) => {
      if (node.type !== initial.type || node.attrs.language !== 'mermaid') return false
      void draw(node.textContent)
      return true
    },
    stopEvent: ({ target }) => target === image,
    ignoreMutation: ({ type, target }) => type !== 'selection' && !contentDOM.contains(target),
    destroy: () => {
      latest = null
    },
  }
}

const mermaidView = $view(
  codeBlockSchema.node,
  () => (node, view, getPos) =>
    node.attrs.language === 'mermaid'
      ? mermaidBlock(node, view, getPos)
      : {
          ...codeBlock(String(node.attrs.language)),
          update: (next) => next.type === node.type && next.attrs.language === node.attrs.language,
        },
)

const editedBlock = $prose(
  () =>
    new Plugin({
      props: {
        decorations: ({ doc, selection: { $head } }) =>
          $head.parent.attrs.language === 'mermaid'
            ? DecorationSet.create(doc, [
                Decoration.node($head.before(), $head.after(), { class: 'is-editing' }),
              ])
            : null,
      },
    }),
)

export const mermaidBlocks = [mermaidView, editedBlock].flat()
