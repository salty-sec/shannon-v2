// A small icon set, drawn inline (1.6 px strokes on a 20 px grid), so nothing is fetched.
import type { SVGProps } from 'react'

type IconProps = SVGProps<SVGSVGElement> & { size?: number }

function Icon({ size = 16, children, ...props }: IconProps & { children: React.ReactNode }) {
  return (
    <svg width={size} height={size} viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth={1.6}
      strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" {...props}>
      {children}
    </svg>
  )
}

/** Shannon's mark: a signal crossing a threshold, read as bits. */
export const Logo = ({ size = 22 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
    <rect x="1" y="1" width="22" height="22" rx="6" fill="var(--accent-soft)" />
    <path d="M4 14.5c2.2 0 2.6-6 4.8-6s2.4 7 4.6 7 2.6-5 4.8-5h1.8" fill="none" stroke="var(--accent)" strokeWidth="1.9" strokeLinecap="round" />
    <circle cx="8.8" cy="8.5" r="1.3" fill="var(--signal)" />
    <circle cx="13.4" cy="15.5" r="1.3" fill="var(--signal)" />
  </svg>
)

export const IconPlus = (p: IconProps) => <Icon {...p}><path d="M10 4v12M4 10h12" /></Icon>
export const IconFolder = (p: IconProps) => <Icon {...p}><path d="M2.5 6.5a2 2 0 0 1 2-2h3l2 2h6a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2z" /></Icon>
export const IconTerminal = (p: IconProps) => <Icon {...p}><rect x="2.5" y="3.5" width="15" height="13" rx="2" /><path d="M6 8l2.5 2L6 12M10.5 12.5h3.5" /></Icon>
export const IconPen = (p: IconProps) => <Icon {...p}><path d="M12.5 4.5l3 3L7 16H4v-3z" /><path d="M11 6l3 3" /></Icon>
export const IconFilePlus = (p: IconProps) => <Icon {...p}><path d="M11.5 2.5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V7z" /><path d="M11.5 2.5V7H16M10 10v4M8 12h4" /></Icon>
export const IconEye = (p: IconProps) => <Icon {...p}><path d="M1.5 10S4.5 4.5 10 4.5 18.5 10 18.5 10 15.5 15.5 10 15.5 1.5 10 1.5 10z" /><circle cx="10" cy="10" r="2.5" /></Icon>
export const IconCommand = (p: IconProps) => <Icon {...p}><path d="M7 7h6v6H7z" /><path d="M7 7V5.5A1.5 1.5 0 1 0 5.5 7zM13 7V5.5A1.5 1.5 0 1 1 14.5 7zM7 13v1.5A1.5 1.5 0 1 1 5.5 13zM13 13v1.5a1.5 1.5 0 1 0 1.5-1.5z" /></Icon>
export const IconSearch = (p: IconProps) => <Icon {...p}><circle cx="8.5" cy="8.5" r="5" /><path d="M12.5 12.5L17 17" /></Icon>
export const IconAgent = (p: IconProps) => <Icon {...p}><circle cx="10" cy="7" r="3" /><path d="M4.5 17a5.5 5.5 0 0 1 11 0" /></Icon>
export const IconTool = (p: IconProps) => <Icon {...p}><path d="M13.5 3.5a3.5 3.5 0 0 0-3.3 4.6L4 14.3 5.7 16l6.2-6.2a3.5 3.5 0 0 0 4.6-3.3l-2 1.2-1.7-1.7z" /></Icon>
export const IconSend = (p: IconProps) => <Icon {...p}><path d="M10 16V4M5 9l5-5 5 5" /></Icon>
export const IconStop = (p: IconProps) => <Icon {...p}><rect x="5.5" y="5.5" width="9" height="9" rx="1.5" fill="currentColor" stroke="none" /></Icon>
export const IconCheck = (p: IconProps) => <Icon {...p}><path d="M4 10.5l3.5 3.5L16 5.5" /></Icon>
export const IconX = (p: IconProps) => <Icon {...p}><path d="M5 5l10 10M15 5L5 15" /></Icon>
export const IconNote = (p: IconProps) => <Icon {...p}><path d="M5.5 2.5h8a1.5 1.5 0 0 1 1.5 1.5v12a1.5 1.5 0 0 1-1.5 1.5h-8A1.5 1.5 0 0 1 4 16V4a1.5 1.5 0 0 1 1.5-1.5z" /><path d="M7.5 6.5h5M7.5 9.5h5M7.5 12.5h3" /></Icon>
export const IconRefresh = (p: IconProps) => <Icon {...p}><path d="M16 10a6 6 0 1 1-1.8-4.3M16 3.5v3h-3" /></Icon>
export const IconExternal = (p: IconProps) => <Icon {...p}><path d="M11 3.5h5.5V9M16.5 3.5L9 11M14 12v3.5a1 1 0 0 1-1 1H4.5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1H8" /></Icon>
export const IconGlobe = (p: IconProps) => <Icon {...p}><circle cx="10" cy="10" r="7" /><path d="M3 10h14M10 3c2 2.2 2.8 4.5 2.8 7s-.8 4.8-2.8 7c-2-2.2-2.8-4.5-2.8-7S8 5.2 10 3z" /></Icon>
export const IconLayers = (p: IconProps) => <Icon {...p}><path d="M10 3l7 3.5-7 3.5-7-3.5z" /><path d="M3 10l7 3.5 7-3.5M3 13.5L10 17l7-3.5" /></Icon>
export const IconChevron = (p: IconProps) => <Icon {...p}><path d="M7.5 5l5 5-5 5" /></Icon>
export const IconSpark = (p: IconProps) => <Icon {...p}><path d="M10 2.5l1.6 4.4 4.4 1.6-4.4 1.6L10 14.5l-1.6-4.4L4 8.5l4.4-1.6zM15.5 13l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z" /></Icon>
export const IconPower = (p: IconProps) => <Icon {...p}><path d="M10 3v6M6 5.5a6 6 0 1 0 8 0" /></Icon>
export const IconSidebar = (p: IconProps) => <Icon {...p}><rect x="2.5" y="3.5" width="15" height="13" rx="2" /><path d="M7.5 3.5v13" /></Icon>
export const IconPanelRight = (p: IconProps) => <Icon {...p}><rect x="2.5" y="3.5" width="15" height="13" rx="2" /><path d="M12.5 3.5v13" /></Icon>
export const IconMinus = (p: IconProps) => <Icon {...p}><path d="M4 10h12" /></Icon>
export const IconGear = (p: IconProps) => <Icon {...p}><circle cx="10" cy="10" r="2.6" /><path d="M10 2.5v2.2M10 15.3v2.2M2.5 10h2.2M15.3 10h2.2M4.7 4.7l1.5 1.5M13.8 13.8l1.5 1.5M4.7 15.3l1.5-1.5M13.8 6.2l1.5-1.5" /></Icon>
export const IconPointer = (p: IconProps) => <Icon {...p}><path d="M5 3.5l10 6-4.4 1.3 2.9 5.2-1.9 1-2.9-5.2L5 15z" /></Icon>
export const IconKeyboard = (p: IconProps) => <Icon {...p}><rect x="2.5" y="5.5" width="15" height="9" rx="2" /><path d="M5.5 8.5h.5M8.5 8.5h.5M11.5 8.5h.5M14 8.5h.5M6.5 11.5h7" /></Icon>
export const IconMore = (p: IconProps) => <Icon {...p}><circle cx="4.5" cy="10" r="0.6" /><circle cx="10" cy="10" r="0.6" /><circle cx="15.5" cy="10" r="0.6" /></Icon>
export const IconCopy = (p: IconProps) => <Icon {...p}><rect x="7" y="7" width="10" height="10" rx="2" /><path d="M13 4.5V4a1.5 1.5 0 0 0-1.5-1.5h-7A1.5 1.5 0 0 0 3 4v7a1.5 1.5 0 0 0 1.5 1.5H5" /></Icon>
export const IconMic = (p: IconProps) => <Icon {...p}><rect x="7.5" y="2.5" width="5" height="9" rx="2.5" /><path d="M4.5 9.5a5.5 5.5 0 0 0 11 0M10 15v2.5" /></Icon>
export const IconBell = (p: IconProps) => <Icon {...p}><path d="M5 13.5V9a5 5 0 0 1 10 0v4.5l1.2 1.5H3.8zM8.3 17.2a2 2 0 0 0 3.4 0" /></Icon>
export const IconPaperclip = (p: IconProps) => <Icon {...p}><path d="M15.5 9.5l-5.8 5.8a3.6 3.6 0 0 1-5.1-5.1l6.4-6.4a2.4 2.4 0 0 1 3.4 3.4l-6.4 6.4a1.2 1.2 0 0 1-1.7-1.7l5.8-5.8" /></Icon>
export const IconFile = (p: IconProps) => <Icon {...p}><path d="M11.5 2.5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V7z" /><path d="M11.5 2.5V7H16" /></Icon>
export const IconShield = (p: IconProps) => <Icon {...p}><path d="M10 2.5l6 2.4v4.4c0 3.9-2.5 6.8-6 8.2-3.5-1.4-6-4.3-6-8.2V4.9z" /></Icon>
export const IconApprove = (p: IconProps) => <Icon {...p}><circle cx="10" cy="10" r="7" /><path d="M6.9 10.3l2.1 2.1 4.1-4.4" /></Icon>
export const IconGauge = (p: IconProps) => <Icon {...p}><path d="M3.5 14.5a7 7 0 1 1 13 0" /><path d="M10 12l3.2-4.2" /><circle cx="10" cy="12.5" r="1" fill="currentColor" stroke="none" /></Icon>
export const IconCode = (p: IconProps) => <Icon {...p}><path d="M7 5.5L2.5 10 7 14.5M13 5.5l4.5 4.5-4.5 4.5M11.5 4l-3 12" /></Icon>
export const IconPlug = (p: IconProps) => <Icon {...p}><path d="M7 2.5v4M13 2.5v4M5 6.5h10v3a5 5 0 0 1-10 0zM10 14.5v3" /></Icon>
/** A goal: a target. */
export const IconTarget = (p: IconProps) => <Icon {...p}><circle cx="10" cy="10" r="7" /><circle cx="10" cy="10" r="3.6" /><circle cx="10" cy="10" r="0.9" fill="currentColor" stroke="none" /></Icon>
export const IconPulse = (p: IconProps) => <Icon {...p}><path d="M2 10.5h3.2l2-5.5 3.6 10 2.2-6 1.2 1.5H18" /></Icon>
/** A VM: a screen with a stand, and a box drawn in it. */
export const IconVm = (p: IconProps) => <Icon {...p}><rect x="2.5" y="3.5" width="15" height="10" rx="1.5" /><path d="M7 17h6M10 13.5V17" /><rect x="7.5" y="6.5" width="5" height="4" rx="0.6" /></Icon>
export const IconGrid = (p: IconProps) => <Icon {...p}><rect x="3" y="3" width="5.5" height="5.5" rx="1" /><rect x="11.5" y="3" width="5.5" height="5.5" rx="1" /><rect x="3" y="11.5" width="5.5" height="5.5" rx="1" /><rect x="11.5" y="11.5" width="5.5" height="5.5" rx="1" /></Icon>

/** A swarm: three agents on one wire. */
export const IconSwarm = (p: IconProps) => <Icon {...p}><circle cx="10" cy="4.5" r="2.2" /><circle cx="4.2" cy="14.5" r="2.2" /><circle cx="15.8" cy="14.5" r="2.2" /><path d="M9 6.6l-3.6 5.9M11 6.6l3.6 5.9M6.6 14.5h6.8" /></Icon>
export const IconHome = (p: IconProps) => <Icon {...p}><path d="M3 9.5L10 3.5l7 6M5 8.5V16h10V8.5" /></Icon>
export const IconList = (p: IconProps) => <Icon {...p}><path d="M3 5.5l1.3 1.3L6.5 4.5M3 13.5l1.3 1.3 2.2-2.3M9.5 6h7.5M9.5 14h7.5" /></Icon>
/** A branch: one line, and another that leaves it. */
export const IconBranch = (p: IconProps) => <Icon {...p}><circle cx="6" cy="4.8" r="1.9" /><circle cx="6" cy="15.2" r="1.9" /><circle cx="14" cy="6.8" r="1.9" /><path d="M6 6.7v6.6M14 8.7c0 3-3.2 3.3-5.6 3.9" /></Icon>
export const IconDiff = (p: IconProps) => <Icon {...p}><path d="M11.5 2.5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V7z" /><path d="M10 7v5M7.5 9.5h5M7.5 14.5h5" /></Icon>
export const IconComputer = (p: IconProps) => <Icon {...p}><rect x="2.5" y="3.5" width="15" height="10" rx="1.5" /><path d="M7 17h6M10 13.5V17" /></Icon>
export const IconPalette = (p: IconProps) => <Icon {...p}><path d="M10 2.8a7.2 7.2 0 1 0 0 14.4c1.4 0 1.7-1 1.2-1.9-.6-1.1 0-2.3 1.3-2.3h1.7a3 3 0 0 0 3-3C17.2 6 14 2.8 10 2.8z" /><circle cx="6.5" cy="9" r=".7" fill="currentColor" /><circle cx="9" cy="6" r=".7" fill="currentColor" /><circle cx="12.8" cy="6.6" r=".7" fill="currentColor" /></Icon>
export const IconInfo = (p: IconProps) => <Icon {...p}><circle cx="10" cy="10" r="7" /><path d="M10 9.2v4.3M10 6.4v.1" /></Icon>
export const IconChat = (p: IconProps) => <Icon {...p}><path d="M4.5 3.5h11a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H9.5L5.5 17v-3.5h-1a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2z" /></Icon>
export const IconPhone = (p: IconProps) => <Icon {...p}><rect x="6" y="2.5" width="8" height="15" rx="1.8" /><path d="M9 15h2" /></Icon>
export const IconUndo = (p: IconProps) => <Icon {...p}><path d="M7.5 4.5L4 8l3.5 3.5M4.3 8H12a4 4 0 0 1 0 8H9" /></Icon>
export const IconQuestion = (p: IconProps) => <Icon {...p}><circle cx="10" cy="10" r="7" /><path d="M8 8a2 2 0 1 1 2.8 1.9c-.6.3-.8.7-.8 1.4M10 13.7v.1" /></Icon>
/** The window's own buttons, drawn finer than the rest. */
export const WinMinimize = () => <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M2 6.5h8" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" /></svg>
export const WinMaximize = () => <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><rect x="2" y="2" width="8" height="8" rx="1.6" fill="none" stroke="currentColor" strokeWidth="1.2" /></svg>
export const WinRestore = () => <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><rect x="1.5" y="3.5" width="7" height="7" rx="1.4" fill="none" stroke="currentColor" strokeWidth="1.2" /><path d="M4 1.7h4.8a1.5 1.5 0 0 1 1.5 1.5V8" fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" /></svg>
export const WinClose = () => <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" /></svg>

/** Betty's tools, by what they do. */
const TOOLS: Record<string, [(p: IconProps) => React.ReactElement, string]> = {
  bash: [IconTerminal, 'Run'],
  bash_output: [IconTerminal, 'Check on'],
  bash_stop: [IconStop, 'Stop'],
  git: [IconBranch, 'Git'],
  read: [IconEye, 'Read'],
  write: [IconFilePlus, 'Write'],
  edit: [IconPen, 'Edit'],
  glob: [IconSearch, 'Find files'],
  grep: [IconSearch, 'Search'],
  todo: [IconList, 'Tasks'],
  ask_user: [IconQuestion, 'Question'],
  exit_plan_mode: [IconNote, 'Plan'],
  skill: [IconSpark, 'Skill'],
  notebook: [IconNote, 'Notebook'],
  memory: [IconNote, 'Memory'],
  python: [IconCode, 'Python'],
  web_search: [IconGlobe, 'Search the web'],
  web_get: [IconGlobe, 'Read a page'],
  look_at_page: [IconEye, 'Look at page'],
  read_page: [IconFile, 'Read page'],
  click: [IconPointer, 'Click'],
  type: [IconKeyboard, 'Type'],
  vm: [IconVm, 'VM'],
  vm_run: [IconVm, 'Run in VM'],
  vm_get: [IconVm, 'Copy from VM'],
  vm_internet: [IconVm, 'VM internet'],
  serial: [IconPlug, 'Serial'],
  board_post: [IconChat, 'Message'],
  board_read: [IconChat, 'Read the board'],
  board_agents: [IconSwarm, 'Check the team'],
  board_watch: [IconSwarm, 'Look in on'],
  board_put_file: [IconFile, 'Hand over'],
  board_get_file: [IconFile, 'Pick up'],
  board_files: [IconFile, 'Board files'],
  board_assign: [IconList, 'Give a task'],
  board_change: [IconList, 'Change a task'],
  board_take: [IconList, 'Take a task'],
  board_task: [IconList, 'Task'],
  board_tasks: [IconList, 'Task list'],
  mcp__person__send_file: [IconFile, 'Send you'],
}
/** A tool's icon and its name as people read it; another program's tools (MCP) as "tool · server". */
export function toolFace(name: string): { Icon: (p: IconProps) => React.ReactElement; label: string } {
  const mcp = /^mcp__(.+?)__(.+)$/.exec(name)
  const known = TOOLS[mcp && mcp[1] === 'board' ? mcp[2] : name]
  if (known) return { Icon: known[0], label: known[1] }
  return { Icon: IconTool, label: mcp ? `${mcp[2].replace(/_/g, ' ')} · ${mcp[1]}` : name.replace(/_/g, ' ') }
}
