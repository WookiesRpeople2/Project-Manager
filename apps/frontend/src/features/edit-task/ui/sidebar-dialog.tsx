import type { ReactNode } from 'react'

import { Button } from '@/shared/ui/button'
import { Dialog, DialogClose, DialogContent, DialogTitle, DialogTrigger } from '@/shared/ui/dialog'

interface Props {
  title: string
  count: number
  children: ReactNode
}

export const SidebarDialog = ({ title, count, children }: Props) => (
  <Dialog>
    <DialogTrigger render={<Button variant="outline" className="justify-between self-end" />}>
      {title}
      <span className="text-muted-foreground tabular-nums">{count}</span>
    </DialogTrigger>
    <DialogContent className="h-auto max-h-[calc(100dvh-4rem)] w-[min(48rem,calc(100%-2rem))]">
      <header className="flex items-center justify-between gap-3 border-b border-border px-5 py-3">
        <DialogTitle>{title}</DialogTitle>
        <DialogClose>Close</DialogClose>
      </header>
      <div className="min-h-0 overflow-auto p-5">{children}</div>
    </DialogContent>
  </Dialog>
)
