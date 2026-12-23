import { useId, type ReactNode } from 'react'

interface Props {
  title: string
  children: ReactNode
}

export const TaskSection = ({ title, children }: Props) => {
  const id = useId()

  return (
    <section aria-labelledby={id} className="grid min-w-0 gap-3">
      <h3 id={id} className="text-base">
        {title}
      </h3>
      {children}
    </section>
  )
}
