export const normalizeTaskLists = (markdown: string): string =>
  markdown.replaceAll(
    /^(\s*)(?:[-*+]\s+)?\[([ xX])\](\s+)(.*)$/gm,
    (_match, indent: string, mark: string, space: string, text: string) =>
      `${indent}- [${mark.toLowerCase()}]${space}${text}`,
  )
