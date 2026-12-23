import { Popover as PopoverPrimitive } from '@base-ui/react/popover'
import { cn } from 'cn'

const Popover = ({ ...props }: PopoverPrimitive.Root.Props) => (
  <PopoverPrimitive.Root data-slot="popover" {...props} />
)

const PopoverTrigger = ({ ...props }: PopoverPrimitive.Trigger.Props) => (
  <PopoverPrimitive.Trigger data-slot="popover-trigger" {...props} />
)

const PopoverContent = ({
  className,
  align = 'start',
  sideOffset = 4,
  ...props
}: PopoverPrimitive.Popup.Props &
  Pick<PopoverPrimitive.Positioner.Props, 'align' | 'sideOffset'>) => (
  <PopoverPrimitive.Portal>
    <PopoverPrimitive.Positioner
      align={align}
      sideOffset={sideOffset}
      className="isolate z-50 outline-none"
    >
      <PopoverPrimitive.Popup
        data-slot="popover-content"
        className={cn(
          'flex max-h-(--available-height) w-80 max-w-(--available-width) origin-(--transform-origin) flex-col rounded-md border border-border bg-popover text-popover-foreground shadow-panel duration-100 outline-none data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95',
          className,
        )}
        {...props}
      />
    </PopoverPrimitive.Positioner>
  </PopoverPrimitive.Portal>
)

export { Popover, PopoverContent, PopoverTrigger }
