export interface ProjectChatTreeItem {
  readonly id: string;
  readonly title: string;
  readonly children?: readonly ProjectChatTreeItem[];
}

export interface TreeRow extends ProjectChatTreeItem {
  readonly kind: 'project' | 'chat' | 'subAgent';
  readonly parent: TreeRow | null;
  readonly level: number;
  readonly position: number;
  readonly siblingCount: number;
  readonly expanded: boolean | null;
}

export function visibleTreeRows(
  projects: readonly ProjectChatTreeItem[],
  collapsedRows: ReadonlySet<string>,
): TreeRow[] {
  const rows: TreeRow[] = [];

  function appendRows(
    items: readonly ProjectChatTreeItem[],
    kind: TreeRow['kind'],
    parent: TreeRow | null,
  ): void {
    items.forEach((item, index) => {
      const row: TreeRow = {
        ...item,
        kind,
        parent,
        level: (parent?.level ?? 0) + 1,
        position: index + 1,
        siblingCount: items.length,
        expanded: item.children?.length ? !collapsedRows.has(item.id) : null,
      };
      rows.push(row);
      if (row.expanded && item.children) {
        appendRows(item.children, kind === 'project' ? 'chat' : 'subAgent', row);
      }
    });
  }

  appendRows(projects, 'project', null);
  return rows;
}

export function updateTreeItems(
  items: readonly ProjectChatTreeItem[],
  id: string,
  title: string | null,
): ProjectChatTreeItem[] {
  return items.flatMap((item) => {
    if (item.id === id) {
      return title === null ? [] : [{ ...item, title }];
    }
    return item.children
      ? [{ ...item, children: updateTreeItems(item.children, id, title) }]
      : [item];
  });
}

export function containsChat(item: ProjectChatTreeItem, chatId: string): boolean {
  return item.id === chatId || !!item.children?.some((child) => containsChat(child, chatId));
}
