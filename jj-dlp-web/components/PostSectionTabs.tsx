'use client';

import { PostItem, PostSection } from '@/lib/jjdlp-types';
import { AccountRef, countSection } from '@/lib/jjdlp-posts';

interface PostSectionTabsProps {
  posts: PostItem[];
  section: PostSection;
  account: AccountRef | null;
  onChange: (next: PostSection) => void;
}

/** Unviewed / Viewed / Starred (and Failed when present) filter bar. */
export function PostSectionTabs({ posts, section, account, onChange }: PostSectionTabsProps) {
  const failed = countSection(posts, 'failed', account);
  const items: Array<{ key: PostSection; label: string; count: number }> = [
    { key: 'unviewed', label: 'Unviewed', count: countSection(posts, 'unviewed', account) },
    { key: 'viewed', label: 'Viewed', count: countSection(posts, 'viewed', account) },
    { key: 'starred', label: 'Starred', count: countSection(posts, 'starred', account) },
    ...(failed > 0 || section === 'failed'
      ? [{ key: 'failed' as const, label: 'Failed', count: failed }]
      : []),
  ];

  return (
    <div className="flex w-full items-center gap-1 overflow-x-auto rounded-xl border border-[var(--jj-border)] bg-[var(--jj-surface)] p-1 sm:w-auto">
      {items.map((item) => {
        const active = section === item.key;
        return (
          <button
            key={item.key}
            type="button"
            onClick={() => onChange(item.key)}
            className={`flex min-h-[40px] flex-1 items-center justify-center gap-1.5 rounded-lg px-3 text-xs font-medium transition-colors whitespace-nowrap sm:flex-initial ${
              active
                ? 'bg-[var(--jj-accent)] text-[#060913]'
                : 'text-[var(--jj-muted)] hover:text-[var(--jj-text)]'
            }`}
          >
            <span>{item.label}</span>
            <span className={`font-mono tabular-nums ${active ? 'text-[#060913]/80' : 'text-[var(--jj-muted)]'}`}>
              {item.count}
            </span>
          </button>
        );
      })}
    </div>
  );
}
