import { Textarea } from '@/shared/ui/textarea'

interface Props {
  value: string
  onChange: ((value: string) => void) | undefined
}

export const PlainTextEditor = ({ value, onChange }: Props) => (
  <Textarea
    aria-label="Document content"
    className="min-h-[50vh] flex-1 resize-none px-6 py-[1.35rem] text-[1.05rem] leading-[1.7] tracking-[0.01em]"
    value={value}
    spellCheck
    readOnly={onChange === undefined}
    onChange={(event) => onChange?.(event.target.value)}
  />
)
