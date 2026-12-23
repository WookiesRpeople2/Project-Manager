import { Tabs as TabsPrimitive } from '@base-ui/react/tabs'
import { cn } from 'cn'

const Tabs = ({ className, orientation = 'horizontal', ...props }: TabsPrimitive.Root.Props) => (
  <TabsPrimitive.Root
    data-slot="tabs"
    data-orientation={orientation}
    className={cn('flex min-h-0 flex-1 flex-col', className)}
    {...props}
  />
)

const TabsList = ({ className, ...props }: TabsPrimitive.List.Props) => (
  <TabsPrimitive.List
    data-slot="tabs-list"
    className={cn('flex gap-[0.15rem] border-b border-border px-4 pt-[0.4rem]', className)}
    {...props}
  />
)

const TabsTrigger = ({ className, ...props }: TabsPrimitive.Tab.Props) => (
  <TabsPrimitive.Tab
    data-slot="tabs-trigger"
    className={cn(
      'border-b-2 border-transparent px-[0.7rem] py-[0.55rem] font-semibold text-muted-foreground capitalize transition-colors outline-none hover:text-foreground focus-visible:text-foreground focus-visible:underline disabled:opacity-50 data-active:border-brand data-active:text-foreground',
      className,
    )}
    {...props}
  />
)

const TabsContent = ({ className, ...props }: TabsPrimitive.Panel.Props) => (
  <TabsPrimitive.Panel
    data-slot="tabs-content"
    className={cn('outline-none', className)}
    {...props}
  />
)

export { Tabs, TabsList, TabsTrigger, TabsContent }
