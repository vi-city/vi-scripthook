import {
  ArrowDownToLine,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  FileCode,
  Folder,
  FolderOpen,
  type IconNode,
  Loader,
  Minus,
  Package,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Square,
  Trash2,
  Unplug,
  X,
  createElement,
} from "lucide";

type Child = Node | string | null | undefined | false;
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
  check: Check,
  chevronDown: ChevronDown,
  chevronRight: ChevronRight,
  copy: Copy,
  file: FileCode,
  folder: Folder,
  folderOpen: FolderOpen,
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
  trash: Trash2,
  unplug: Unplug,
  x: X,
} satisfies Record<string, IconNode>;

export function icon(name: keyof typeof ICONS, size = 14): SVGElement {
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
