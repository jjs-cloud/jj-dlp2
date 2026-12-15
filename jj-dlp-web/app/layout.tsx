import type { Metadata, Viewport } from 'next';
import './globals.css';

export const metadata: Metadata = {
  title: 'jj-dlp',
  description: 'Mobile-friendly web interface for jj-dlp.',
};

export const viewport: Viewport = {
  width: 'device-width',
  initialScale: 1,
  viewportFit: 'cover',
  themeColor: '#070b1a',
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" data-skin="glass" className="dark" suppressHydrationWarning>
      <body className="min-h-dvh antialiased selection:bg-[var(--jj-accent)]/25 selection:text-[var(--jj-text)]" suppressHydrationWarning>
        {children}
      </body>
    </html>
  );
}
