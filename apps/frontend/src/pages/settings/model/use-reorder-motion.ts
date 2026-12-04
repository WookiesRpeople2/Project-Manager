import { useLayoutEffect, useRef } from 'react'

const EASE_OUT = 'cubic-bezier(0.23, 1, 0.32, 1)'

const prefersReducedMotion = (): boolean =>
  window.matchMedia('(prefers-reduced-motion: reduce)').matches

export const useReorderMotion = () => {
  const nodes = useRef(new Map<string, HTMLElement>())
  const tops = useRef(new Map<string, number>())

  useLayoutEffect(() => {
    const previous = tops.current
    const next = new Map<string, number>()
    const reduce = prefersReducedMotion()
    nodes.current.forEach((node, id) => {
      const top = node.offsetTop
      next.set(id, top)
      const before = previous.get(id)
      if (reduce || before === undefined || Math.abs(before - top) < 1) return
      node.animate(
        [{ transform: `translateY(${before - top}px)` }, { transform: 'translateY(0)' }],
        { duration: 220, easing: EASE_OUT },
      )
    })
    tops.current = next
  })

  return (id: string) => (node: HTMLElement | null) => {
    if (node === null) nodes.current.delete(id)
    else nodes.current.set(id, node)
  }
}
