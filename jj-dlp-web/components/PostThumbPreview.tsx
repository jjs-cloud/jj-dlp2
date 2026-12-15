'use client';

import { useState } from 'react';
import { ImageIcon, Video } from 'lucide-react';
import { PostItem } from '@/lib/jjdlp-types';

interface PostThumbPreviewProps {
  post: PostItem;
  dimmed?: boolean;
}

export function PostThumbPreview({ post, dimmed }: PostThumbPreviewProps) {
  const [failed, setFailed] = useState(false);

  const fallback = (
    <div className="flex h-full w-full flex-col items-center justify-center gap-2 bg-[var(--jj-bg)]/70 px-4 text-center">
      {post.photo ? (
        <ImageIcon className="h-7 w-7 text-[var(--jj-muted)]" />
      ) : (
        <Video className="h-7 w-7 text-[var(--jj-muted)]" />
      )}
      <span className="text-xs text-[var(--jj-muted)]">No preview</span>
    </div>
  );

  if (!post.has_thumb || failed) {
    return fallback;
  }

  return (
    <img
      src={`/api/posts/thumb/${encodeURIComponent(post.id)}`}
      alt={post.title || `${post.account} post thumbnail`}
      referrerPolicy="no-referrer"
      onError={() => setFailed(true)}
      className={`h-full w-full object-cover transition-opacity duration-200 ${dimmed ? 'opacity-60' : 'opacity-100'}`}
    />
  );
}
