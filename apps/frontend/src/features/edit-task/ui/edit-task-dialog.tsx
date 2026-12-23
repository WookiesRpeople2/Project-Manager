import type { ProjectBoard, Task } from '@/shared/api'
import { Dialog, DialogClose, DialogContent, DialogTitle } from '@/shared/ui/dialog'

import { TaskEditor } from './task-editor'

interface Props {
  projectId: string
  task: Task
  board: ProjectBoard
  canChangeFields?: boolean
  onClose: () => void
  onUpdated?: (task: Task) => void
}

export const EditTaskDialog = ({
  projectId,
  task,
  board,
  canChangeFields,
  onClose,
  onUpdated,
}: Props) => (
  <Dialog open onOpenChange={(open) => !open && onClose()}>
    <DialogContent>
      <TaskEditor
        projectId={projectId}
        task={task}
        board={board}
        heading={
          <DialogTitle className="font-mono text-sm font-medium whitespace-nowrap text-muted-foreground">
            TASK-{task.task_number}
          </DialogTitle>
        }
        hasPageLink
        canChangeFields={canChangeFields}
        actions={<DialogClose>Close</DialogClose>}
        onDeleted={onClose}
        onUpdated={onUpdated}
      />
    </DialogContent>
  </Dialog>
)
