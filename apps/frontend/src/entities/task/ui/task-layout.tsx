import type { ReactNode } from 'react'

interface Props {
  sidebar: ReactNode
  children: ReactNode
}

export const TaskLayout = ({ sidebar, children }: Props) => (
  <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_18rem] max-[800px]:flex max-[800px]:flex-col max-[800px]:overflow-auto">
    <div className="grid min-w-0 content-start gap-7 overflow-auto p-5 max-[800px]:overflow-visible">
      {children}
    </div>
    <aside
      aria-label="Task details"
      className="grid content-start gap-[0.9rem] overflow-auto border-l border-border p-5 max-[800px]:order-first max-[800px]:grid-cols-2 max-[800px]:overflow-visible max-[800px]:border-b max-[800px]:border-l-0"
    >
      {sidebar}
    </aside>
  </div>
)
