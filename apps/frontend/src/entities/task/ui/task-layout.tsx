import { useState, type ReactNode } from 'react'

import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/ui/tabs'

interface Props {
  sidebar: ReactNode
  requirements?: ReactNode
  children: ReactNode
}

const PANEL =
  'grid min-w-0 flex-1 content-start gap-7 overflow-auto p-5 max-[800px]:overflow-visible'

export const TaskLayout = ({ sidebar, requirements, children }: Props) => {
  const [tab, setTab] = useState('details')
  const hasRequirements = requirements !== undefined

  return (
    <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_18rem] max-[800px]:flex max-[800px]:flex-col max-[800px]:overflow-auto">
      <Tabs
        value={hasRequirements ? tab : 'details'}
        onValueChange={setTab}
        className="min-w-0 max-[800px]:flex-none"
      >
        {hasRequirements && (
          <TabsList>
            <TabsTrigger value="details">Details</TabsTrigger>
            <TabsTrigger value="requirements">Requirements</TabsTrigger>
          </TabsList>
        )}
        <TabsContent value="details" keepMounted className={PANEL}>
          {children}
        </TabsContent>
        {hasRequirements && (
          <TabsContent value="requirements" keepMounted className={PANEL}>
            {requirements}
          </TabsContent>
        )}
      </Tabs>
      <aside
        aria-label="Task details"
        className="grid content-start gap-[0.9rem] overflow-auto border-l border-border p-5 max-[800px]:order-first max-[800px]:grid-cols-2 max-[800px]:overflow-visible max-[800px]:border-b max-[800px]:border-l-0"
      >
        {sidebar}
      </aside>
    </div>
  )
}
