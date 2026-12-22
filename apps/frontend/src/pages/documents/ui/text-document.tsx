import { useQuery } from '@tanstack/react-query'
import { useEffect, useEffectEvent, useRef, useState } from 'react'

import { documentQueries, useCanEdit, type DocumentAttachment } from '@/shared/api'
import { useSaveState } from '@/shared/lib/use-save-state'
import { useAppForm } from '@/shared/ui/form'
import { Markdown } from '@/shared/ui/markdown'
import { MarkdownEditor, type MarkdownEditorHandle } from '@/shared/ui/markdown-editor'
import { SaveStatus } from '@/shared/ui/save-status'

import { useAttachmentMutations, useDocumentMutations } from '../api/use-document-mutations'
import {
  attachmentMarkdown,
  attachmentPath,
  isMarkdownDocument,
  withoutAttachment,
  type DocumentDraft,
} from '../model/document-text'
import { AttachButtons } from './attach-buttons'
import { AttachmentList } from './attachment-list'
import { DocumentMenus } from './document-menus'
import { DocumentToolbar } from './document-toolbar'
import type { DocumentViewerProps } from './document-viewer'
import { PlainTextEditor } from './plain-text-editor'

const AUTOSAVE_DELAY = 500

interface Props extends DocumentViewerProps {
  initialContent: string
}

export const TextDocument = ({ initialContent, ...props }: Props) => {
  const { projectId, document, isNew, report } = props
  const { data: attachments = [] } = useQuery(documentQueries.attachments(projectId, document.id))
  const canEdit = useCanEdit(projectId)
  const { update } = useDocumentMutations()
  const attachmentMutations = useAttachmentMutations(projectId, document.id)
  const { state: saveState, track } = useSaveState()
  const [initialDraft] = useState<DocumentDraft>({ name: document.name, content: initialContent })
  const [isMarkdown] = useState(() => isMarkdownDocument(document))
  const savedDraft = useRef(initialDraft)
  const isRemoved = useRef(false)
  const editor = useRef<MarkdownEditorHandle>(null)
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

  const upload = async (file: File): Promise<DocumentAttachment | null> => {
    report.clear()
    try {
      return await attachmentMutations.upload.mutateAsync({
        params: { path },
        body: { file, name: file.name },
      })
    } catch (error) {
      report.failure(error)
      return null
    }
  }

  const insert = (attachment: DocumentAttachment) =>
    editor.current?.insert(attachmentMarkdown(projectId, attachment))

  const attach = async (file: File) => {
    const attachment = await upload(file)
    if (attachment !== null) insert(attachment)
  }

  const uploadImage = async (file: File) => {
    const attachment = await upload(file)
    return attachment === null ? '' : attachmentPath(projectId, attachment)
  }

  const detach = async (attachment: DocumentAttachment) => {
    try {
      await attachmentMutations.remove.mutateAsync({
        params: { path: { ...path, attachment_id: attachment.id } },
      })
      const { content } = form.state.values
      const next = withoutAttachment(content, projectId, attachment)
      if (next !== content) editor.current?.replace(next)
    } catch (error) {
      report.failure(error)
    }
  }

  return (
    <form.AppForm>
      <DocumentToolbar title={<SaveStatus state={saveState} className="text-left" />}>
        {canEdit && (
          <AttachButtons
            isPending={attachmentMutations.upload.isPending}
            onSelect={(file) => void attach(file)}
          />
        )}
        <DocumentMenus
          {...props}
          onBeforeRemove={() => {
            isRemoved.current = true
          }}
        />
      </DocumentToolbar>
      <div className="mx-auto flex w-full max-w-[54rem] flex-1 flex-col">
        <form.AppField name="name">
          {(field) => (
            <field.TextField
              aria-label="Document title"
              placeholder="Untitled"
              readOnly={!canEdit}
              className="mb-3 h-auto rounded-none border-none bg-transparent px-0 py-1 text-[2rem] leading-tight font-bold tracking-[-0.03em] min-[721px]:pl-[5.25rem]"
              autoFocus={isNew}
              onFocus={(event) => isNew && event.target.select()}
              onKeyDown={(event) => {
                if (event.key !== 'Enter' || event.nativeEvent.isComposing) return
                event.preventDefault()
                editor.current?.focus()
              }}
            />
          )}
        </form.AppField>
        <form.AppField name="content">
          {(field) => {
            if (!isMarkdown) {
              return (
                <PlainTextEditor
                  value={field.state.value}
                  onChange={canEdit ? field.handleChange : undefined}
                />
              )
            }
            return canEdit ? (
              <MarkdownEditor
                ref={editor}
                label="Document content"
                placeholder="Write something, or type / for blocks"
                defaultValue={initialContent}
                hasBlockMenu
                onChange={field.handleChange}
                onFile={(file) => void attach(file)}
                onImage={uploadImage}
              />
            ) : (
              <Markdown className="markdown-document min-h-0 w-full flex-1 px-0 min-[721px]:pl-[5.25rem]">
                {field.state.value}
              </Markdown>
            )
          }}
        </form.AppField>
        <AttachmentList
          projectId={projectId}
          attachments={attachments}
          onInsert={canEdit && isMarkdown ? insert : undefined}
          onRemove={canEdit ? (attachment) => void detach(attachment) : undefined}
        />
      </div>
    </form.AppForm>
  )
}
