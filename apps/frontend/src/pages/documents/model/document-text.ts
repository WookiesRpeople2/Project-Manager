import { filePath, type Document, type DocumentAttachment } from '@/shared/api'

export const isTextDocument = ({ kind, mime }: Document): boolean =>
  kind === 'md' || kind === 'readme' || mime.startsWith('text/')

export const isMarkdownDocument = ({ mime }: Document): boolean => mime.includes('markdown')

export const isImage = ({ mime }: { mime: string }): boolean => mime.startsWith('image/')

export const attachmentPath = (
  projectId: string,
  { document_id, id }: DocumentAttachment,
): string =>
  filePath('/api/projects/{project_id}/documents/{doc_id}/attachments/{attachment_id}/raw', {
    project_id: projectId,
    doc_id: document_id,
    attachment_id: id,
  })

export const attachmentMarkdown = (projectId: string, attachment: DocumentAttachment): string => {
  const link = `[${attachment.name}](${attachmentPath(projectId, attachment)})`
  return isImage(attachment) ? `!${link}` : link
}

export const withoutAttachment = (
  content: string,
  projectId: string,
  attachment: DocumentAttachment,
): string => {
  const path = RegExp.escape(attachmentPath(projectId, attachment))
  return content.replaceAll(new RegExp(`!?\\[[^\\]]*\\]\\(${path}(?:\\s+"[^"]*")?\\)`, 'g'), '')
}

export interface DocumentDraft {
  name: string
  content: string
}
