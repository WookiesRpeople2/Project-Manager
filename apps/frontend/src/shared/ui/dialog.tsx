import { Dialog as DialogPrimitive } from '@base-ui/react/dialog'
import { cn } from 'cn'

import { Button } from '@/shared/ui/button'

const Dialog = ({ ...props }: DialogPrimitive.Root.Props) => (
  <DialogPrimitive.Root data-slot="dialog" {...props} />
)

const DialogTrigger = ({ ...props }: DialogPrimitive.Trigger.Props) => (
  <DialogPrimitive.Trigger data-slot="dialog-trigger" {...props} />
)

const DialogPortal = ({ ...props }: DialogPrimitive.Portal.Props) => (
  <DialogPrimitive.Portal data-slot="dialog-portal" {...props} />
)

const DialogOverlay = ({ className, ...props }: DialogPrimitive.Backdrop.Props) => (
  <DialogPrimitive.Backdrop
    data-slot="dialog-overlay"
    className={cn(
      'fixed inset-0 z-50 bg-black/55 data-open:animate-in data-open:duration-150 data-open:fade-in-0',
      className,
    )}
    {...props}
  />
)

const DialogClose = (props: DialogPrimitive.Close.Props) => (
  <DialogPrimitive.Close
    data-slot="dialog-close"
    render={<Button variant="outline" />}
    {...props}
  />
)

const DialogContent = ({ className, children, ...props }: DialogPrimitive.Popup.Props) => (
  <DialogPortal>
    <DialogOverlay />
    <DialogPrimitive.Popup
      data-slot="dialog-content"
      className={cn(
        'fixed top-1/2 left-1/2 z-50 flex h-[min(54rem,calc(100dvh-2rem))] w-[min(68rem,calc(100%-2rem))] -translate-x-1/2 -translate-y-1/2 flex-col rounded-xl border border-border bg-card text-card-foreground shadow-panel outline-none data-open:animate-in data-open:duration-150 data-open:fade-in-0 data-open:zoom-in-95 max-[800px]:h-dvh max-[800px]:w-full max-[800px]:rounded-none max-[800px]:border-0',
        className,
      )}
      {...props}
    >
      {children}
    </DialogPrimitive.Popup>
  </DialogPortal>
)

const DialogTitle = ({ className, ...props }: DialogPrimitive.Title.Props) => (
  <DialogPrimitive.Title
    data-slot="dialog-title"
    className={cn('text-base font-medium text-foreground', className)}
    {...props}
  />
)

export { Dialog, DialogClose, DialogContent, DialogTitle, DialogTrigger }
