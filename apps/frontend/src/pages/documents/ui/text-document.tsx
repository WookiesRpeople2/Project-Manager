import { useQuery } from '@tanstack/react-query'
import { useEffect, useEffectEvent, useRef, useState } from 'react'

import { documentQueries, useCanEdit, type DocumentAttachment } from '@/shared/api'
import { useSaveState } from '@/shared/lib/use-save-state'
import { useAppForm } from '@/shared/ui/form'
import { Markdown } from '@/shared/ui/markdown'
import { SaveStatus } from '@/shared/ui/save-status'

import { useAttachmentMutations, useDocumentMutations } from '../api/use-document-mutations'
import { attachmentMarkdown, withoutAttachment, type DocumentDraft } from '../model/document-text'
import { AttachButtons } from './attach-buttons'
import { AttachmentList } from './attachment-list'
import { DocumentMenus } from './document-menus'
import { DocumentName } from './document-name'
import { DocumentToolbar } from './document-toolbar'
import type { DocumentViewerProps } from './document-viewer'
import { MarkdownEditor } from './markdown-editor'

const AUTOSAVE_DELAY = 500

interface Props extends DocumentViewerProps {
  initialContent: string
}

export const TextDocument = ({ initialContent, ...props }: Props) => {
  const { projectId, document, startsEditing, report } = props
  const { data: attachments = [] } = useQuery(documentQueries.attachments(projectId, document.id))
  const canEdit = useCanEdit(projectId)
  const { update } = useDocumentMutations()
  const attachmentMutations = useAttachmentMutations(projectId, document.id)
  const { state: saveState, track } = useSaveState()
  const [isEditing, setIsEditing] = useState(startsEditing)
  const [initialDraft] = useState<DocumentDraft>({ name: document.name, content: initialContent })
  const savedDraft = useRef(initialDraft)
  const isRemoved = useRef(false)
  const editor = useRef<HTMLTextAreaElement>(null)
  const path = { project_id: projectId, doc_id: document.id }

  const form = useAppForm({
    defaultValues: initialDraft,
    listeners: {
      onChangeDebounceMs: AUTOSAVE_DELAY,
      onChange: ({ formApi }) => void formApi.handleSubmit(),
    },
    onSubmit: async ({ value }) => {
      const { name, content } = savedDraft.current
      const isSaved = value.name === name && value.content === content
      if (isRemoved.current || isSaved) return
      savedDraft.current = value
      report.clear()
      try {
        await track(() => update.mutateAsync({ params: { path }, body: value }))
      } catch (error) {
        report.failure(error)
      }
    },
  })

  const flush = useEffectEvent(() => void form.handleSubmit())
  useEffect(() => () => flush(), [])

  const insert = (snippet: string) => {
    const { content } = form.state.values
    const start = editor.current?.selectionStart ?? content.length
    const end = editor.current?.selectionEnd ?? content.length
    form.setFieldValue('content', `${content.slice(0, start)}${snippet}${content.slice(end)}`)
    requestAnimationFrame(() => {
      editor.current?.focus()
      editor.current?.setSelectionRange(start + snippet.length, start + snippet.length)
    })
  }

  const attach = async (file: File) => {
    report.clear()
    try {
      const attachment = await attachmentMutations.upload.mutateAsync({
        params: { path },
        body: { file, name: file.name },
      })
      if (isEditing) insert(attachmentMarkdown(projectId, attachment))
    } catch (error) {
      report.failure(error)
    }
  }

  const detach = async (attachment: DocumentAttachment) => {
    try {
      await attachmentMutations.remove.mutateAsync({
        params: { path: { ...path, attachment_id: attachment.id } },
      })
      form.setFieldValue('content', (content) => withoutAttachment(content, projectId, attachment))
    } catch (error) {
      report.failure(error)
    }
  }

  const title = isEditing ? (
    <>
      <form.AppField name="name">
        {(field) => (
          <field.TextField
            aria-label="Document title"
            className="flex-1 px-3 text-[1.15rem] font-[650]"
          />
        )}
      </form.AppField>
      <SaveStatus state={saveState} className="shrink-0 pt-[0.45rem] text-left" />
    </>
  ) : (
    <DocumentName name={document.name} />
  )

  return (
    <form.AppForm>
      <DocumentToolbar title={title}>
        {isEditing && (
          <AttachButtons
            isPending={attachmentMutations.upload.isPending}
            onSelect={(file) => void attach(file)}
          />
        )}
        <DocumentMenus
          {...props}
          editing={{ isActive: isEditing, onToggle: () => setIsEditing((isOpen) => !isOpen) }}
          onBeforeRemove={() => {
            isRemoved.current = true
          }}
        />
      </DocumentToolbar>
      <AttachmentList
        projectId={projectId}
        attachments={attachments}
        onInsert={
          isEditing ? (attachment) => insert(attachmentMarkdown(projectId, attachment)) : undefined
        }
        onRemove={canEdit ? (attachment) => void detach(attachment) : undefined}
      />
      <form.AppField name="content">
        {(field) =>
          isEditing ? (
            <MarkdownEditor
              ref={editor}
              value={field.state.value}
              onChange={field.handleChange}
              onFile={(file) => void attach(file)}
            />
          ) : (
            <Markdown className="markdown-document min-h-0 w-full flex-1">
              {field.state.value}
            </Markdown>
          )
        }
      </form.AppField>
    </form.AppForm>
  )
}
