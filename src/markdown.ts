// Markdown for the model's replies: GitHub's kind, code highlighted, and cleaned, since what a model writes can hold
// anything (including HTML from pages and files it read).
import DOMPurify from 'dompurify'
import hljs from 'highlight.js/lib/common'
import { Marked } from 'marked'

const escape = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')

const marked = new Marked({
  gfm: true,
  renderer: {
    code({ text, lang }) {
      const language = lang && hljs.getLanguage(lang) ? lang : undefined
      const body = language ? hljs.highlight(text, { language, ignoreIllegals: true }).value : escape(text)
      return `<div class="code"><div class="code-top"><span>${escape(lang || 'text')}</span><button type="button" class="code-copy">Copy</button></div><pre><code>${body}</code></pre></div>`
    },
  },
})

export const renderMarkdown = (source: string): string => DOMPurify.sanitize(marked.parse(source, { async: false }) as string)

const BY_ENDING: Record<string, string> = { py: 'python', rs: 'rust', ts: 'typescript', tsx: 'typescript', js: 'javascript', mjs: 'javascript', jsx: 'javascript', sh: 'bash', toml: 'ini', yml: 'yaml', md: 'markdown', html: 'xml', svg: 'xml', h: 'c', hpp: 'cpp' }

/** A file's text highlighted by its name, as HTML (escaped when the kind isn't known, or it's very long). */
export function highlight(text: string, name: string): string {
  const ending = name.split('.').pop()?.toLowerCase() ?? ''
  const language = BY_ENDING[ending] ?? ending
  return text.length < 200_000 && hljs.getLanguage(language) ? hljs.highlight(text, { language, ignoreIllegals: true }).value : escape(text)
}
