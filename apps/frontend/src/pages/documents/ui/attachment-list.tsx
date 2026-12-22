import { Trash } from 'lucide-react'

import { withToken, type DocumentAttachment } from '@/shared/api'
import { Button } from '@/shared/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/shared/ui/tooltip'

import { attachmentPath, isImage } from '../model/document-text'

interface Props {
  projectId: string
  attachments: readonly DocumentAttachment[]
  onInsert?: (attachment: DocumentAttachment) => void
  onRemove?: (attachment: DocumentAttachment) => void
}

export const AttachmentList = ({ projectId, attachments, onInsert, onRemove }: Props) =>
  attachments.length === 0 ? null : (
    <div className="mb-3 flex flex-wrap gap-3 pt-3 pb-4">
      {attachments.map((attachment) => {
        const url = withToken(attachmentPath(projectId, attachment))
        return (
          <div key={attachment.id} className="grid w-[140px] gap-[0.35rem]">
            {isImage(attachment) ? (
              <Tooltip>
                <TooltipTrigger
                  render={
                    <button
                      type="button"
                      aria-label="Insert into doc"
                      disabled={onInsert === undefined}
                      className="block h-24 overflow-hidden rounded-md border border-border bg-background"
                      onClick={() => onInsert?.(attachment)}
                    />
                  }
                >
                  <img src={url} alt={attachment.name} className="size-full object-cover" />
                </TooltipTrigger>
                <TooltipContent>Insert into doc</TooltipContent>
              </Tooltip>
            ) : (
              <a
                href={url}
                target="_blank"
                rel="noreferrer"
                className="flex min-h-24 items-center rounded-md border border-border bg-background p-3 text-[0.85rem] break-words text-brand hover:underline"
              >
                {attachment.name}
              </a>
            )}
            <div className="flex flex-col gap-[0.15rem] text-xs">
              <span className="text-muted-foreground">{attachment.name}</span>
              {onRemove && (
                <Button
                  variant="outline"
                  size="xs"
                  className="self-start [&_svg]:size-3"
                  onClick={() => onRemove(attachment)}
                >
                  <Trash />
                  Remove
                </Button>
              )}
            </div>
          </div>
        )
      })}
    </div>
  )
