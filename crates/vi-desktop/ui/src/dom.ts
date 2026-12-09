import {
  Activity,
  ArrowDown,
  ArrowDownToLine,
  Braces,
  Check,
  ChevronDown,
  ChevronRight,
  CodeXml,
  Copy,
  Ellipsis,
  Eye,
  File,
  FileCode,
  FilePlus,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  Hourglass,
  type IconNode,
  Image,
  Info,
  Lightbulb,
  Loader,
  Minus,
  OctagonX,
  Package,
  Pause,
  Pencil,
  Play,
  Power,
  PowerOff,
  Plus,
  RefreshCw,
  Search,
  SquareCode,
  Square,
  Trash2,
  TriangleAlert,
  Type,
  Unplug,
  X,
  createElement,
} from "lucide";

export type Child = Node | string | null | undefined | false;
type Props = Partial<{
  class: string;
  title: string;
  disabled: boolean;
  onclick: (event: MouseEvent) => void;
}>;

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Props = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  if (props.class) element.className = props.class;
  if (props.title) element.title = props.title;
  if (props.onclick) (element as HTMLElement).addEventListener("click", props.onclick);
  if (props.disabled && "disabled" in element) (element as HTMLButtonElement).disabled = true;
  element.append(...children.filter((child): child is Node | string => child != null && child !== false));
  return element;
}

const ICONS = {
  activity: Activity,
  arrowDown: ArrowDown,
  hourglass: Hourglass,
  info: Info,
  pause: Pause,
  stopped: OctagonX,
  check: Check,
  chevronDown: ChevronDown,
  chevronRight: ChevronRight,
  copy: Copy,
  more: Ellipsis,
  eye: Eye,
  newFile: FilePlus,
  tip: Lightbulb,
  power: Power,
  powerOff: PowerOff,
  code: SquareCode,
  warn: TriangleAlert,
  file: FileCode,
  markup: CodeXml,
  style: Braces,
  text: FileText,
  font: Type,
  picture: Image,
  blank: File,
  folder: Folder,
  folderOpen: FolderOpen,
  newFolder: FolderPlus,
  install: ArrowDownToLine,
  loader: Loader,
  minimize: Minus,
  maximize: Square,
  restore: Copy,
  script: Package,
  pencil: Pencil,
  play: Play,
  plus: Plus,
  reload: RefreshCw,
  search: Search,
  trash: Trash2,
  unplug: Unplug,
  x: X,
} satisfies Record<string, IconNode>;

export type IconName = keyof typeof ICONS;

export function icon(name: IconName, size = 14): SVGElement {
  return createElement(ICONS[name], { class: "icon", width: size, height: size });
}

export function fill(parent: Element, ...children: Child[]): void {
  parent.replaceChildren(...children.filter((child): child is Node | string => child != null && child !== false));
}

export function must<T extends Element>(selector: string): T {
  const found = document.querySelector<T>(selector);
  if (!found) throw new Error(`the page has no ${selector}`);
  return found;
}
